use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{header, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use subvisual::{render_cmd_with_style, Style};
use tempfile::TempDir;
use tokio::sync::Semaphore;

#[derive(Clone)]
struct App {
    root: Arc<TempDir>,
    assets: Arc<Mutex<HashMap<String, TempDir>>>,
    renders: Arc<Semaphore>,
}

#[derive(Deserialize)]
struct Upload {
    kind: String,
}

#[derive(Serialize)]
struct Asset {
    id: String,
}

#[derive(Deserialize)]
struct Export {
    id: String,
    kind: String,
    seconds: Option<u32>,
    #[serde(default)]
    style: Style,
}

type ApiError = (StatusCode, String);
fn bad(message: impl ToString) -> ApiError {
    (StatusCode::BAD_REQUEST, message.to_string())
}
fn internal(message: impl ToString) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, message.to_string())
}

// A loopback listener and strict Host/Origin checks protect the local file API
// from cross-site requests and DNS rebinding.
async fn local_only(req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let local = host == "localhost:8765" || host == "127.0.0.1:8765";
    let origin_ok = req.headers().get(header::ORIGIN).is_none_or(|v| {
        v.to_str()
            .ok()
            .is_some_and(|s| s == format!("http://{host}"))
    });
    if !local || !origin_ok {
        return (StatusCode::FORBIDDEN, "Local access only").into_response();
    }
    next.run(req).await
}

async fn upload(
    State(app): State<App>,
    Query(q): Query<Upload>,
    body: Bytes,
) -> Result<Json<Asset>, ApiError> {
    if !matches!(q.kind.as_str(), "png" | "video") || body.is_empty() {
        return Err(bad("Choose a PNG or video file"));
    }
    if q.kind == "png" && !body.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(bad("The image must be a PNG"));
    }
    let dir = tempfile::Builder::new()
        .prefix("asset-")
        .tempdir_in(app.root.path())
        .map_err(internal)?;
    let id = dir
        .path()
        .file_name()
        .ok_or_else(|| internal("Invalid temporary directory"))?
        .to_string_lossy()
        .into_owned();
    let path = dir.path().join(if q.kind == "png" {
        "input.png"
    } else if body.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        "input.webm"
    } else {
        "input.video"
    });
    tokio::fs::write(path, body).await.map_err(internal)?;
    app.assets.lock().map_err(internal)?.insert(id.clone(), dir);
    Ok(Json(Asset { id }))
}

async fn remove(State(app): State<App>, Path(id): Path<String>) -> StatusCode {
    if let Ok(mut assets) = app.assets.lock() {
        assets.remove(&id);
    }
    StatusCode::NO_CONTENT
}

async fn export(State(app): State<App>, Json(e): Json<Export>) -> Result<Response, ApiError> {
    if !matches!(e.kind.as_str(), "png" | "video") {
        return Err(bad("Choose text, an image, or a video source"));
    }
    let seconds = match (e.kind.as_str(), e.seconds) {
        ("png", Some(seconds @ 1..=30)) => seconds,
        ("video", None) => 3600,
        _ => {
            return Err(bad(
                "Text and image duration must be between 1 and 30 seconds",
            ))
        }
    };
    let input: PathBuf = {
        let assets = app.assets.lock().map_err(internal)?;
        let dir = assets
            .get(&e.id)
            .ok_or_else(|| bad("Source expired. Select it again."))?;
        dir.path().join(if e.kind == "png" {
            "input.png"
        } else if dir.path().join("input.webm").is_file() {
            "input.webm"
        } else {
            "input.video"
        })
    };
    let permit = app.renders.clone().try_acquire_owned().map_err(|_| {
        (
            StatusCode::TOO_MANY_REQUESTS,
            "An export is already running".into(),
        )
    })?;
    let job = tempfile::Builder::new()
        .prefix("render-")
        .tempdir_in(app.root.path())
        .map_err(internal)?;
    let output = job.path().join("illusion.mp4");
    let bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let _permit = permit;
        render_cmd_with_style(&input, &output, e.kind == "video", seconds, e.style)
            .map_err(|err| err.to_string())?;
        let data = std::fs::read(output).map_err(|err| err.to_string())?;
        drop(job);
        Ok(data)
    })
    .await
    .map_err(internal)?
    .map_err(bad)?;
    Ok((
        [
            (header::CONTENT_TYPE, "video/mp4"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=illusion.mp4",
            ),
        ],
        bytes,
    )
        .into_response())
}

#[tokio::main]
async fn main() {
    let app = App {
        root: Arc::new(tempfile::tempdir().expect("temporary directory")),
        assets: Arc::new(Mutex::new(HashMap::new())),
        renders: Arc::new(Semaphore::new(1)),
    };
    let router = Router::new()
        .route(
            "/",
            get(|| async { axum::response::Html(include_str!("../../web/index.html")) }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../../web/app.js"),
                )
            }),
        )
        .route(
            "/style.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css")],
                    include_str!("../../web/style.css"),
                )
            }),
        )
        .route(
            "/particles.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../../web/particles.js"),
                )
            }),
        )
        .route("/api/assets", post(upload))
        .route("/api/assets/{id}", delete(remove))
        .route("/api/export", post(export))
        .layer(DefaultBodyLimit::max(100 * 1024 * 1024))
        .layer(middleware::from_fn(local_only))
        .with_state(app);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8765")
        .await
        .expect("Port 8765 is unavailable");
    println!("Subvisual Studio is running at http://127.0.0.1:8765");
    axum::serve(listener, router).await.expect("Server failed");
}
