//! Interfaz de la app. Solo escucha en este equipo y exige la clave.

use std::{convert::Infallible, sync::Arc};

use anyhow::{Context, anyhow, ensure};
use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::{Method, StatusCode, header},
    middleware::{self, Next},
    response::{
        Html, IntoResponse, Redirect, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, patch, post, put},
};
use fast_clip_core::{
    config::Config,
    language,
    library::{Clip, file_name},
    media, t,
};
use fast_clip_platform::{autostart, monitors};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_stream::{Stream, StreamExt, wrappers::BroadcastStream};

use crate::{
    App, Command,
    files::{self, Failure},
    links, lock, online, purge_later,
};

type Shared = State<Arc<App>>;
pub type Reply<T = StatusCode> = Result<T, Failure>;

pub const DONE: StatusCode = StatusCode::NO_CONTENT;
const COOKIE: &str = "fast_clip_key";
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; media-src 'self'; \
                      connect-src 'self'; form-action 'none'; frame-ancestors 'none'; base-uri 'none'";

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/icon.png", get(crate::files::icon))
        .route(
            "/app.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css")],
                    include_str!("../ui/app.css"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../ui/app.js"),
                )
            }),
        )
        .route("/api/state", get(state))
        .route("/api/events", get(events))
        .route("/api/settings", put(settings))
        .route("/api/pause", put(pause))
        .route("/api/quit", post(quit))
        .route("/api/clips/{id}", patch(edit).delete(delete))
        .route("/api/clips/{id}/restore", post(restore))
        .route("/api/clips/{id}/share", post(share))
        .route(
            "/api/clips/{id}/online",
            put(online::upload).delete(online::remove),
        )
        .route("/api/cloud", put(online::configure).delete(online::forget))
        .route("/api/clips/{id}/download", post(download))
        .route("/api/clips/{id}/video", get(video))
        .route("/api/clips/{id}/thumb", get(thumb))
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .with_state(app)
}

#[derive(Deserialize)]
struct Entry {
    key: Option<String>,
}

/// Otras webs abiertas en el navegador también pueden llamar a 127.0.0.1:
/// - `Host` frena los dominios que apuntan aquí a propósito.
/// - La clave frena a cualquiera que no sea la app.
/// - La cabecera propia frena peticiones enviadas desde otro puerto local.
async fn guard(
    State(app): Shared,
    Query(entry): Query<Entry>,
    request: Request,
    next: Next,
) -> Response {
    let headers = request.headers();
    let text = |name| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    };
    if text(header::HOST) != format!("127.0.0.1:{}", app.connection.port) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if request.uri().path() == "/" && entry.key.as_deref() == Some(&app.connection.key) {
        // La clave pasa a una cookie y desaparece de la barra de direcciones.
        let cookie = format!(
            "{COOKIE}={}; HttpOnly; SameSite=Strict; Path=/",
            app.connection.key
        );
        return ([(header::SET_COOKIE, cookie)], Redirect::to("/")).into_response();
    }
    let expected = format!("{COOKIE}={}", app.connection.key);
    if !text(header::COOKIE)
        .split("; ")
        .any(|cookie| cookie == expected)
    {
        return (
            StatusCode::FORBIDDEN,
            t!(
                "Abre fastclips desde la aplicación.",
                "Open fastclips from the app."
            ),
        )
            .into_response();
    }
    if request.method() != Method::GET && !headers.contains_key("x-fast-clip") {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

async fn index() -> impl IntoResponse {
    (
        [
            (header::CONTENT_SECURITY_POLICY, POLICY),
            (header::CACHE_CONTROL, "no-store"),
        ],
        // La página nace en su idioma: así no se ve cambiar al abrirla.
        Html(include_str!("../ui/index.html").replace(
            "lang=\"es\"",
            &format!("lang=\"{}\"", language::current().code()),
        )),
    )
}

/// Trabajo con disco o programas externos, fuera de los hilos del servidor.
pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .with_context(|| t!("tarea interrumpida", "task interrupted"))?
}

async fn state(State(app): Shared) -> Reply<Json<Value>> {
    let value = blocking(move || {
        let config = app.config();
        let monitors: Vec<_> = monitors::list()
            .unwrap_or_default()
            .into_iter()
            .map(|m| json!({ "name": m.name, "primary": m.primary }))
            .collect();
        let status = lock(&app.status).clone();
        Ok(json!({
            "clips": app.library.list()?,
            "status": status,
            "config": config,
            "clips_dir": config.clips_dir()?,
            "monitors": monitors,
            "autostart": autostart::is_enabled(),
            "cloud": online::public(lock(&app.cloud).as_ref()),
            "uploads": lock(&app.uploads).clone(),
        }))
    })
    .await?;
    Ok(Json(value))
}

async fn events(State(app): Shared) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let changes =
        BroadcastStream::new(app.changes.subscribe()).map(|_| Ok(Event::default().data("changed")));
    Sse::new(changes).keep_alive(KeepAlive::default())
}

pub fn find(app: &App, id: i64) -> Reply<Clip> {
    app.library.get(id)?.ok_or_else(Failure::not_found)
}

#[derive(Deserialize)]
struct Edit {
    title: Option<String>,
    game: Option<String>,
    favorite: Option<bool>,
}

async fn edit(State(app): Shared, Path(id): Path<i64>, Json(edit): Json<Edit>) -> Reply {
    let clip = find(&app, id)?;
    if let Some(on) = edit.favorite {
        app.library.set_favorite(id, on)?;
    }
    if edit.title.is_some() || edit.game.is_some() {
        let title = edit.title.unwrap_or(clip.title);
        app.library
            .rename(id, &title, edit.game.or(clip.game).as_deref())?;
    }
    app.changed();
    Ok(DONE)
}

async fn delete(State(app): Shared, Path(id): Path<i64>) -> Reply {
    app.library.delete(id)?;
    online::cancel(&app, id);
    app.changed();
    purge_later(app);
    Ok(DONE)
}

async fn restore(State(app): Shared, Path(id): Path<i64>) -> Reply {
    app.library.restore(id)?;
    app.changed();
    Ok(DONE)
}

async fn share(State(app): Shared, Path(id): Path<i64>) -> Reply<Json<Value>> {
    let clip = find(&app, id)?;
    if let Some(url) = clip.online {
        return Ok(Json(json!({ "url": url, "public": true })));
    }
    let url = links::url(&app, &clip).await?;
    app.library.share(id)?;
    Ok(Json(json!({ "url": url })))
}

/// Copia el clip en Descargas con su título como nombre.
async fn download(State(app): Shared, Path(id): Path<i64>) -> Reply<Json<Value>> {
    let clip = find(&app, id)?;
    let name = blocking(move || {
        let dirs = directories::UserDirs::new().with_context(|| {
            t!(
                "no se encuentra la carpeta personal del usuario",
                "your home folder was not found"
            )
        })?;
        let dir = dirs.download_dir().with_context(|| {
            t!(
                "no se encuentra la carpeta Descargas",
                "the Downloads folder was not found"
            )
        })?;
        let stem = file_name(&clip.title);
        for n in 1..1000 {
            let name = if n == 1 {
                format!("{stem}.mp4")
            } else {
                format!("{stem} ({n}).mp4")
            };
            // `create_new` reserva el nombre: nunca se pisa un archivo.
            match std::fs::File::create_new(dir.join(&name)) {
                Ok(mut target) => {
                    let copied = std::fs::File::open(&clip.path)
                        .and_then(|mut s| std::io::copy(&mut s, &mut target));
                    if let Err(e) = copied {
                        let _ = std::fs::remove_file(dir.join(&name));
                        return Err(e).with_context(|| {
                            t!("no se pudo copiar el clip", "the clip could not be copied")
                        });
                    }
                    return Ok(name);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    return Err(e).with_context(|| {
                        t!(
                            "no se puede escribir en Descargas",
                            "cannot write to Downloads"
                        )
                    });
                }
            }
        }
        Err(anyhow!(t!(
            "demasiadas copias en Descargas",
            "too many copies in Downloads"
        )))
    })
    .await?;
    Ok(Json(json!({ "name": name })))
}

async fn video(State(app): Shared, Path(id): Path<i64>, request: Request) -> Reply<Response> {
    let clip = find(&app, id)?;
    Ok(files::send(&clip.path, request, "no-cache").await)
}

async fn thumb(State(app): Shared, Path(id): Path<i64>, request: Request) -> Reply<Response> {
    let clip = find(&app, id)?;
    let path = app.thumb(id);
    if !path.exists() {
        let target = path.clone();
        blocking(move || media::thumbnail(&clip.path, &target, clip.duration)).await?;
    }
    Ok(files::send(&path, request, "private, max-age=86400").await)
}

#[derive(Deserialize)]
struct Settings {
    config: Config,
    autostart: bool,
}

async fn settings(State(app): Shared, Json(new): Json<Settings>) -> Reply {
    new.config.validate()?;
    if new.autostart != autostart::is_enabled() {
        blocking(move || autostart::set(new.autostart)).await?;
    }
    let old = app.config();
    let moved = new.config.clips_dir != old.clips_dir;
    if moved {
        let dir = new.config.clips_dir()?;
        blocking(move || check_writable(&dir)).await?;
    }
    if new.config != old {
        // Primero lo prueba el grabador: si el atajo no vale, no se guarda nada.
        let (reply, answer) = tokio::sync::oneshot::channel();
        ensure_sent((app.commands)(Command::Configure(
            Box::new(new.config.clone()),
            reply,
        )))?;
        answer
            .await
            .with_context(|| t!("el grabador no contestó", "the recorder did not answer"))??;
        *lock(&app.config) = new.config.clone();
        new.config.save(&app.config_path)?;
        if (old.lan_links, old.link_port) != (new.config.lan_links, new.config.link_port) {
            links::restart(&app).await?;
        }
    }
    if moved {
        let app = app.clone();
        blocking(move || app.tidy()).await?;
    }
    app.changed();
    Ok(DONE)
}

/// Mejor avisar al elegir la carpeta que al guardar el primer clip.
fn check_writable(dir: &std::path::Path) -> anyhow::Result<()> {
    let probe = dir.join(format!(".fastclips-{}", std::process::id()));
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::File::create_new(&probe))
        .and_then(|_| std::fs::remove_file(&probe))
        .with_context(|| {
            t!(
                "no se puede escribir en {}",
                "cannot write to {}",
                dir.display()
            )
        })
}

async fn pause(State(app): Shared, Json(paused): Json<bool>) -> Reply {
    ensure_sent((app.commands)(Command::Pause(paused)))?;
    Ok(DONE)
}

async fn quit(State(app): Shared) -> Reply {
    ensure_sent((app.commands)(Command::Quit))?;
    Ok(DONE)
}

fn ensure_sent(sent: bool) -> anyhow::Result<()> {
    ensure!(
        sent,
        t!("la grabación se está cerrando", "the recorder is closing")
    );
    Ok(())
}
