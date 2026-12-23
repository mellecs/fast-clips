use fast_clip_core::t;
use std::path::Path;

use axum::{
    body::Body,
    extract::Request,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use tower::ServiceExt;
use tower_http::services::ServeFile;

/// Sirve un archivo con soporte de rangos, necesario para saltar en el vídeo.
pub async fn send(path: &Path, request: Request, cache: &'static str) -> Response {
    match ServeFile::new(path).oneshot(request).await {
        Ok(response) => {
            let mut response = response.map(Body::new);
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
            response
        }
        Err(never) => match never {},
    }
}

pub struct Failure(StatusCode, String);

impl Failure {
    pub fn not_found() -> Self {
        Self(
            StatusCode::NOT_FOUND,
            t!("ese clip ya no existe", "that clip no longer exists"),
        )
    }
}

impl<E: Into<anyhow::Error>> From<E> for Failure {
    fn from(error: E) -> Self {
        Self(StatusCode::BAD_REQUEST, format!("{:#}", error.into()))
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

pub async fn icon() -> impl axum::response::IntoResponse {
    let bytes: &[u8] = include_bytes!("../../../assets/icon.png");
    ([("content-type", "image/png")], bytes)
}
