//! Dos servidores separados: el de la app, solo en este equipo y con clave, y
//! el de los enlaces, que únicamente conoce los clips compartidos.

mod api;
mod files;
mod links;
mod online;

use std::{
    net::Ipv4Addr,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, mpsc::Sender},
    time::Duration,
};

use anyhow::{Context, Result};
use fast_clip_core::{
    cloud::Cloud,
    config::Config,
    connection::Connection,
    library::{Library, NewClip},
    media,
};
use fast_clip_platform::trash;
use serde::Serialize;
use tokio::{net::TcpListener, sync::broadcast, task::JoinHandle};

/// Órdenes para el hilo que graba. La respuesta llega por el canal incluido.
pub enum Command {
    Pause(bool),
    Configure(Box<Config>, tokio::sync::oneshot::Sender<Result<()>>),
    Quit,
}

#[derive(Clone, Default, Serialize)]
pub struct Status {
    pub recording: bool,
    pub paused: bool,
    /// Quién codifica y con qué calidad.
    pub detail: Option<String>,
    pub error: Option<String>,
}

pub struct App {
    pub library: Library,
    pub connection: Connection,
    config: Mutex<Config>,
    config_path: PathBuf,
    status: Mutex<Status>,
    thumbs: PathBuf,
    changes: broadcast::Sender<()>,
    commands: Box<dyn Fn(Command) -> bool + Send + Sync>,
    links: tokio::sync::Mutex<Option<JoinHandle<()>>>,
    cloud: Mutex<Option<Cloud>>,
    uploads: Mutex<online::Uploads>,
    /// Lo tiene la subida en marcha; las demás esperan.
    turn: tokio::sync::Mutex<()>,
}

/// Margen para deshacer un borrado.
const UNDO_SECONDS: i64 = 30;

fn cloud_path(config: &std::path::Path) -> PathBuf {
    config.with_file_name("cloud.toml")
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl App {
    pub fn new(
        library: Library,
        config: Config,
        config_path: PathBuf,
        connection: Connection,
        thumbs: PathBuf,
        commands: impl Fn(Command) -> bool + Send + Sync + 'static,
    ) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&thumbs)?;
        // Sin subidas se puede seguir grabando.
        let cloud = Cloud::load(&cloud_path(&config_path)).unwrap_or_else(|e| {
            eprintln!("Las subidas no funcionarán: {e:#}");
            None
        });
        Ok(Arc::new(Self {
            library,
            connection,
            config: Mutex::new(config),
            config_path,
            status: Mutex::default(),
            thumbs,
            changes: broadcast::channel(16).0,
            commands: Box::new(commands),
            links: tokio::sync::Mutex::default(),
            cloud: Mutex::new(cloud),
            uploads: Mutex::default(),
            turn: tokio::sync::Mutex::default(),
        }))
    }

    pub fn set_status(&self, status: Status) {
        *lock(&self.status) = status;
        self.changed();
    }

    /// Avisa a las ventanas abiertas para que se actualicen.
    pub fn changed(&self) {
        let _ = self.changes.send(());
    }

    fn config(&self) -> Config {
        lock(&self.config).clone()
    }

    fn cloud_path(&self) -> PathBuf {
        cloud_path(&self.config_path)
    }

    /// Registra un clip recién guardado y prepara su miniatura.
    pub fn add_clip(
        &self,
        path: &std::path::Path,
        game: Option<&str>,
        created_at: i64,
    ) -> Result<()> {
        let duration = media::duration(path)?;
        let id = self.library.add(&NewClip {
            path,
            game,
            created_at,
            duration,
        })?;
        // Se avisa después de crear la miniatura, para que ya esté al pedirla.
        let thumbnail = media::thumbnail(path, &self.thumb(id), duration);
        self.changed();
        thumbnail
    }

    fn thumb(&self, id: i64) -> PathBuf {
        self.thumbs.join(format!("{id}.jpg"))
    }

    /// Importa clips sueltos y retira los borrados en sesiones anteriores.
    fn tidy(&self) -> Result<()> {
        // Puede fallar sin conexión, si hay que quitar algo de internet.
        if let Err(e) = self.purge() {
            eprintln!("No se pudo retirar un clip borrado: {e:#}");
        }
        let dir = self.config().clips_dir()?;
        if dir.is_dir() && self.library.import(&dir)? > 0 {
            self.changed();
        }
        Ok(())
    }

    fn purge(&self) -> Result<()> {
        self.library.purge(UNDO_SECONDS, |clip| {
            if clip.path.exists() {
                trash::put(&clip.path)?;
            }
            let _ = std::fs::remove_file(self.thumb(clip.id));
            online::retire(self, clip)
        })
    }
}

/// Bloquea el hilo atendiendo la interfaz y los enlaces. Avisa por `ready`
/// cuando ya se puede abrir la ventana.
pub fn serve(app: Arc<App>, listener: std::net::TcpListener, ready: Sender<()>) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    runtime.block_on(async {
        listener.set_nonblocking(true)?;
        let listener = TcpListener::from_std(listener)?;
        if let Err(e) = links::restart(&app).await {
            eprintln!("Los enlaces no funcionarán: {e:#}");
        }
        tokio::task::spawn_blocking({
            let app = app.clone();
            move || {
                if let Err(e) = app.tidy() {
                    eprintln!("No se pudo repasar la carpeta de clips: {e:#}");
                }
            }
        });
        let _ = ready.send(());
        axum::serve(listener, api::router(app))
            .await
            .context("se paró el servidor local")
    })
}

/// Reutiliza puerto y clave si se puede, para que una ventana abierta sobreviva
/// a un reinicio del grabador.
pub fn bind() -> Result<(std::net::TcpListener, Connection)> {
    let previous = Connection::load().ok();
    let reused = previous
        .as_ref()
        .and_then(|c| std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, c.port)).ok());
    let listener = match reused {
        Some(listener) => listener,
        None => std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?,
    };
    let key = previous.map_or_else(fast_clip_core::connection::random_token, |c| c.key);
    let connection = Connection {
        port: listener.local_addr()?.port(),
        key,
    };
    connection.save()?;
    Ok((listener, connection))
}

fn purge_later(app: Arc<App>) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(UNDO_SECONDS as u64 + 2)).await;
        let _ = tokio::task::spawn_blocking(move || {
            if let Err(e) = app.purge() {
                eprintln!("No se pudo retirar un clip borrado: {e:#}");
            }
        })
        .await;
    });
}

#[cfg(test)]
mod tests;
