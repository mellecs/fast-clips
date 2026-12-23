//! Subida de clips al espacio de internet del usuario. Solo sube lo que se pide.

use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use axum::{
    Json,
    extract::{Path, State},
};
use fast_clip_core::{cloud::Cloud, library::Clip, t};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    App,
    api::{DONE, Reply, blocking, find},
    lock,
};

/// Subidas en marcha y las que han fallado, por clip.
pub type Uploads = BTreeMap<i64, Upload>;

#[derive(Clone, Default, Serialize)]
pub struct Upload {
    /// Vacío mientras espera su turno.
    percent: Option<u64>,
    error: Option<String>,
    #[serde(skip)]
    cancelled: Arc<AtomicBool>,
}

/// Cada cuánto se avisa a la ventana del progreso.
const NOTICE: Duration = Duration::from_millis(400);

/// Lo que puede saber la interfaz: la clave secreta nunca vuelve.
pub fn public(cloud: Option<&Cloud>) -> Value {
    cloud.map_or(
        Value::Null,
        |c| json!({ "address": c.address, "public_url": c.public_url, "access_key": c.access_key }),
    )
}

#[derive(Deserialize)]
pub struct Setup {
    address: String,
    public_url: String,
    access_key: String,
    /// Vacía para conservar la que había.
    secret_key: String,
}

pub async fn configure(State(app): State<Arc<App>>, Json(new): Json<Setup>) -> Reply {
    let mut cloud = Cloud {
        address: new.address,
        public_url: new.public_url,
        access_key: new.access_key,
        secret_key: new.secret_key,
    }
    .tidy();
    if cloud.secret_key.is_empty()
        && let Some(old) = &*lock(&app.cloud)
        && old.access_key == cloud.access_key
    {
        cloud.secret_key = old.secret_key.clone();
    }
    blocking(move || {
        cloud.check()?;
        cloud.save(&app.cloud_path())?;
        *lock(&app.cloud) = Some(cloud);
        app.changed();
        Ok(())
    })
    .await?;
    Ok(DONE)
}

/// Olvida las claves. Lo ya subido sigue en internet.
pub async fn forget(State(app): State<Arc<App>>) -> Reply {
    match std::fs::remove_file(app.cloud_path()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    *lock(&app.cloud) = None;
    app.changed();
    Ok(DONE)
}

fn cloud(app: &App) -> Result<Cloud> {
    lock(&app.cloud).clone().with_context(|| {
        t!(
            "falta configurar tu espacio de internet en Ajustes",
            "set up your online bucket in Settings first"
        )
    })
}

/// Empieza a subirlo y contesta enseguida: el progreso va en el estado, así que
/// la subida sigue aunque se cierre la ventana.
pub async fn upload(State(app): State<Arc<App>>, Path(id): Path<i64>) -> Reply {
    let clip = find(&app, id)?;
    let cloud = cloud(&app)?;
    let upload = Upload::default();
    {
        let mut uploads = lock(&app.uploads);
        let busy = uploads.get(&id).is_some_and(|u| u.error.is_none());
        if busy || clip.online.is_some() {
            return Ok(DONE);
        }
        uploads.insert(id, upload.clone());
    }
    app.changed();
    tokio::spawn(async move {
        // De uno en uno, para no repartir la conexión.
        let _turn = app.turn.lock().await;
        let task = {
            let (app, cancelled) = (app.clone(), upload.cancelled.clone());
            blocking(move || send(&app, &cloud, &clip, cancelled))
        };
        let result = task.await;
        let mut uploads = lock(&app.uploads);
        match result {
            Err(e) if !upload.cancelled.load(Ordering::Relaxed) => {
                eprintln!("No se pudo subir un clip: {e:#}");
                if let Some(upload) = uploads.get_mut(&id) {
                    upload.error = Some(format!("{e:#}"));
                }
            }
            _ => drop(uploads.remove(&id)),
        }
        drop(uploads);
        app.changed();
    });
    Ok(DONE)
}

fn send(app: &Arc<App>, cloud: &Cloud, clip: &Clip, cancelled: Arc<AtomicBool>) -> Result<()> {
    ensure!(!cancelled.load(Ordering::Relaxed), "cancelada");
    let (id, watcher) = (clip.id, app.clone());
    if let Some(upload) = lock(&app.uploads).get_mut(&id) {
        upload.percent = Some(0);
    }
    app.changed();
    let late = cancelled.clone();
    let mut noticed = Instant::now();
    let online = cloud.upload(&clip.path, move |sent, total| {
        if noticed.elapsed() >= NOTICE {
            noticed = Instant::now();
            if let Some(upload) = lock(&watcher.uploads).get_mut(&id) {
                upload.percent = Some(sent * 100 / total.max(1));
            }
            watcher.changed();
        }
        !cancelled.load(Ordering::Relaxed)
    })?;
    // Se canceló cuando ya estaba todo enviado.
    if late.load(Ordering::Relaxed) {
        return cloud.remove(&online.object);
    }
    // Si el clip ya no existe, nadie podría borrarlo después de internet.
    if let Err(e) = app.library.set_online(id, Some(&online)) {
        cloud.remove(&online.object)?;
        return Err(e);
    }
    Ok(())
}

pub fn cancel(app: &App, id: i64) {
    if let Some(upload) = lock(&app.uploads).get(&id) {
        upload.cancelled.store(true, Ordering::Relaxed);
    }
}

/// Cancela la subida o quita de internet lo ya subido.
pub async fn remove(State(app): State<Arc<App>>, Path(id): Path<i64>) -> Reply {
    cancel(&app, id);
    let clip = find(&app, id)?;
    if let Some(object) = clip.object {
        let cloud = cloud(&app)?;
        blocking(move || {
            cloud.remove(&object)?;
            app.library.set_online(id, None)?;
            app.changed();
            Ok(())
        })
        .await?;
    }
    Ok(DONE)
}

/// Quita de internet un clip borrado de la biblioteca.
pub fn retire(app: &App, clip: &Clip) -> Result<()> {
    let Some(object) = &clip.object else {
        return Ok(());
    };
    match &*lock(&app.cloud) {
        Some(cloud) if cloud.owns(object) => cloud.clone(),
        // Sin las claves de aquel espacio no se podrá nunca: no se reintenta.
        _ => {
            eprintln!("Un clip borrado sigue en internet, sin claves para quitarlo: {object}");
            return Ok(());
        }
    }
    .remove(object)
}
