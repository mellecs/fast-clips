//! Enlaces para ver un clip en el navegador. Este servidor solo responde a la
//! dirección aleatoria de clips que el usuario ha compartido.

use std::{
    net::{Ipv4Addr, UdpSocket},
    sync::Arc,
};

use anyhow::{Context, Result};
use axum::{
    Router,
    extract::{Path, Query, Request, State},
    http::{HeaderValue, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use fast_clip_core::{
    language,
    library::{Clip, file_name},
    t,
};
use tokio::net::TcpListener;

use crate::{
    App,
    files::{self, Failure},
};

/// Arranca o vuelve a arrancar el servidor con la configuración actual.
pub async fn restart(app: &Arc<App>) -> Result<()> {
    let mut current = app.links.lock().await;
    if let Some(task) = current.take() {
        task.abort();
        let _ = task.await;
    }
    let config = app.config();
    let address = if config.lan_links {
        Ipv4Addr::UNSPECIFIED
    } else {
        Ipv4Addr::LOCALHOST
    };
    let listener = TcpListener::bind((address, config.link_port))
        .await
        .with_context(|| {
            t!(
                "el puerto {} está ocupado",
                "port {} is in use",
                config.link_port
            )
        })?;
    let router = router(app.clone());
    *current = Some(tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    }));
    Ok(())
}

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/icon.png", get(crate::files::icon))
        .route("/v/{token}", get(page))
        .route("/v/{token}/clip.mp4", get(video))
        .with_state(app)
}

pub async fn url(app: &App, clip: &Clip) -> Result<String> {
    anyhow::ensure!(
        app.links.lock().await.is_some(),
        t!(
            "el servidor de enlaces está parado: puerto ocupado",
            "the link server is stopped: its port is in use"
        )
    );
    let config = app.config();
    let host = if config.lan_links {
        lan_address().unwrap_or(Ipv4Addr::LOCALHOST)
    } else {
        Ipv4Addr::LOCALHOST
    };
    Ok(format!(
        "http://{host}:{}/v/{}",
        config.link_port, clip.token
    ))
}

/// Dirección de este equipo en la red. Conectar un socket UDP solo consulta la
/// tabla de rutas: no se envía nada.
fn lan_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

async fn page(State(app): State<Arc<App>>, Path(token): Path<String>) -> Result<Response, Failure> {
    let clip = app.library.shared(&token)?.ok_or_else(Failure::not_found)?;
    let html = include_str!("../ui/clip.html")
        .replace("{{lang}}", language::current().code())
        .replace("{{download}}", &t!("Descargar", "Download"))
        .replace("{{title}}", &escape(&clip.title))
        .replace(
            "{{game}}",
            &escape(clip.game.as_deref().unwrap_or_default()),
        )
        .replace("{{token}}", &clip.token);
    let headers = [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; img-src 'self'; media-src 'self'; style-src 'unsafe-inline'",
        ),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    Ok((headers, Html(html)).into_response())
}

#[derive(serde::Deserialize)]
struct VideoQuery {
    #[serde(default)]
    download: u8,
}

async fn video(
    State(app): State<Arc<App>>,
    Path(token): Path<String>,
    Query(query): Query<VideoQuery>,
    request: Request,
) -> Result<Response, Failure> {
    let clip = app.library.shared(&token)?.ok_or_else(Failure::not_found)?;
    let mut response = files::send(&clip.path, request, "private, no-cache").await;
    if query.download == 1 {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, attachment(&clip.title));
    }
    Ok(response)
}

fn attachment(title: &str) -> HeaderValue {
    let encoded: String = file_name(title)
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    HeaderValue::try_from(format!(
        "attachment; filename=\"clip.mp4\"; filename*=UTF-8''{encoded}.mp4"
    ))
    .expect("solo contiene ASCII")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
