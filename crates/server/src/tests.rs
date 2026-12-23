use std::{path::Path, sync::Arc};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    response::Response,
};
use fast_clip_core::{
    config::Config,
    connection::Connection,
    library::{Library, NewClip},
};
use tower::ServiceExt;

use crate::{App, api, links};

const HOST: &str = "127.0.0.1:4000";
const COOKIE: &str = "fast_clip_key=secreta";

struct Fixture {
    app: Arc<App>,
    dir: std::path::PathBuf,
    id: i64,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fast-clip-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mp4");
        std::fs::write(&clip, "0123456789").unwrap();
        let library = Library::open(&dir.join("library.db")).unwrap();
        let id = library
            .add(&NewClip {
                path: &clip,
                game: Some("<b>Juego"),
                created_at: 1,
                duration: 30.0,
            })
            .unwrap();
        let connection = Connection {
            port: 4000,
            key: "secreta".into(),
        };
        let config = Config {
            link_port: 0,
            clips_dir: Some(dir.clone()),
            ..Config::default()
        };
        let app = App::new(
            library,
            config,
            dir.join("config.toml"),
            connection,
            dir.join("thumbs"),
            |_| true,
        )
        .unwrap();
        Self { app, dir, id }
    }
    fn api(&self) -> Router {
        api::router(self.app.clone())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn send(
    router: Router,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Response {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    router
        .oneshot(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap()
}

async fn text(response: Response) -> String {
    String::from_utf8(
        to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap()
}

#[tokio::test]
async fn api_rejects_everyone_but_the_app() {
    let f = Fixture::new("guard");
    let state = |headers: &'static [(&str, &str)]| send(f.api(), "GET", "/api/state", headers, "");
    assert_eq!(
        state(&[("host", HOST)]).await.status(),
        StatusCode::FORBIDDEN,
        "sin clave"
    );
    assert_eq!(
        state(&[("host", HOST), ("cookie", "fast_clip_key=otra")])
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        state(&[("host", "malo.example:4000"), ("cookie", COOKIE)])
            .await
            .status(),
        StatusCode::FORBIDDEN
    );

    let path = format!("/api/clips/{}", f.id);
    let forged = send(
        f.api(),
        "DELETE",
        &path,
        &[("host", HOST), ("cookie", COOKIE)],
        "",
    )
    .await;
    assert_eq!(
        forged.status(),
        StatusCode::FORBIDDEN,
        "sin la cabecera propia"
    );
    assert_eq!(f.app.library.list().unwrap().len(), 1);

    assert_eq!(
        send(f.api(), "GET", "/?key=mala", &[("host", HOST)], "")
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let entry = send(f.api(), "GET", "/?key=secreta", &[("host", HOST)], "").await;
    assert_eq!(entry.status(), StatusCode::SEE_OTHER);
    let cookie = entry.headers()["set-cookie"].to_str().unwrap();
    assert!(
        cookie.starts_with(COOKIE)
            && cookie.contains("HttpOnly")
            && cookie.contains("SameSite=Strict")
    );
}

#[tokio::test]
async fn edits_deletes_and_restores() {
    let f = Fixture::new("edit");
    let headers = [("host", HOST), ("cookie", COOKIE), ("x-fast-clip", "1")];
    let path = format!("/api/clips/{}", f.id);
    let reply = send(
        f.api(),
        "PATCH",
        &path,
        &headers,
        r#"{"title":"Ace","favorite":true}"#,
    )
    .await;
    assert_eq!(reply.status(), StatusCode::NO_CONTENT);
    let clip = f.app.library.get(f.id).unwrap().unwrap();
    assert_eq!(
        (clip.title.as_str(), clip.favorite, clip.game.as_deref()),
        ("Ace", true, Some("<b>Juego"))
    );

    assert_eq!(
        send(f.api(), "DELETE", &path, &headers, "").await.status(),
        StatusCode::NO_CONTENT
    );
    assert!(f.app.library.list().unwrap().is_empty());
    assert!(
        f.dir.join("clip.mp4").exists(),
        "el archivo espera por si se deshace"
    );
    let restore = send(f.api(), "POST", &format!("{path}/restore"), &headers, "").await;
    assert_eq!(restore.status(), StatusCode::NO_CONTENT);
    assert_eq!(f.app.library.list().unwrap().len(), 1);
    assert_eq!(
        send(f.api(), "PATCH", "/api/clips/99", &headers, "{}")
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn video_supports_seeking() {
    let f = Fixture::new("range");
    let headers = [("host", HOST), ("cookie", COOKIE), ("range", "bytes=2-4")];
    let reply = send(
        f.api(),
        "GET",
        &format!("/api/clips/{}/video", f.id),
        &headers,
        "",
    )
    .await;
    assert_eq!(reply.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(text(reply).await, "234");
}

#[tokio::test]
async fn links_only_show_shared_clips() {
    let f = Fixture::new("links");
    let token = f.app.library.get(f.id).unwrap().unwrap().token;
    let get = |path: String| {
        send(
            links::router(f.app.clone()),
            "GET",
            Box::leak(path.into_boxed_str()),
            &[],
            "",
        )
    };
    assert_eq!(
        get(format!("/v/{token}")).await.status(),
        StatusCode::NOT_FOUND,
        "aún sin compartir"
    );
    f.app.library.share(f.id).unwrap();
    let page = text(get(format!("/v/{token}")).await).await;
    assert!(
        page.contains("&lt;b&gt;Juego") && !page.contains("<b>"),
        "texto sin escapar"
    );
    let video = get(format!("/v/{token}/clip.mp4?download=1")).await;
    assert!(
        video.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .starts_with("attachment")
    );
    assert_eq!(text(video).await, "0123456789");
    for path in ["/", "/api/state", "/v/otro", "/v/..%2f..%2fetc%2fpasswd"] {
        assert_eq!(
            get(path.into()).await.status(),
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    assert!(Path::new(&f.dir).exists());
}

#[tokio::test]
async fn uploads_need_setup_and_never_reveal_the_secret() {
    let f = Fixture::new("cloud");
    let headers = [("host", HOST), ("cookie", COOKIE), ("x-fast-clip", "1")];
    let path = format!("/api/clips/{}/online", f.id);
    let reply = send(f.api(), "PUT", &path, &headers, "").await;
    assert_eq!(reply.status(), StatusCode::BAD_REQUEST, "sin configurar");

    // Nadie escucha ahí: no se guarda lo que no funciona.
    let setup = r#"{"address":"http://127.0.0.1:1/clips","public_url":"http://127.0.0.1:1",
                    "access_key":"id","secret_key":"muy-secreta"}"#;
    let reply = send(f.api(), "PUT", "/api/cloud", &headers, setup).await;
    assert_eq!(reply.status(), StatusCode::BAD_REQUEST);
    assert!(!text(reply).await.contains("Signature"));
    assert!(!f.dir.join("cloud.toml").exists());

    *crate::lock(&f.app.cloud) = Some(fast_clip_core::cloud::Cloud {
        address: "https://a.com/clips".into(),
        public_url: "https://ver.a.com".into(),
        access_key: "id".into(),
        secret_key: "muy-secreta".into(),
    });
    let state = text(send(f.api(), "GET", "/api/state", &headers, "").await).await;
    assert!(state.contains("https://a.com/clips") && !state.contains("muy-secreta"));
    let reply = send(f.api(), "DELETE", "/api/cloud", &headers, "").await;
    assert_eq!(reply.status(), StatusCode::NO_CONTENT);
    assert!(crate::lock(&f.app.cloud).is_none());
}
