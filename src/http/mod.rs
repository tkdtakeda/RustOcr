//! HTTP の窓口。画面（web/）の配信と、/api/* の受付。

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Multipart, Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde_json::json;
use tokio::sync::Notify;
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;

use crate::input::LoaderRegistry;
use crate::jobs::{IncomingFile, JobManager, JobOptions};

/// 1 回に受け付ける合計サイズの上限。
pub const MAX_UPLOAD_BYTES: usize = 1024 * 1024 * 1024;

#[derive(Clone)]
pub struct AppState {
    pub jobs: JobManager,
    pub loaders: Arc<LoaderRegistry>,
    pub shutdown: Arc<Notify>,
}

pub fn router(state: AppState, web_dir: std::path::PathBuf) -> Router {
    let api = Router::new()
        .route("/status", get(status))
        .route("/jobs", post(create_job))
        .route("/jobs/{id}", get(job))
        .route("/jobs/{id}/cancel", post(cancel_job))
        .route("/jobs/{id}/files/{file}/pages/{page}/image", get(page_image))
        .route("/shutdown", post(shutdown))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
        .with_state(state);

    Router::new()
        .nest("/api", api)
        .fallback_service(ServeDir::new(web_dir))
        // 画面のファイルを直したらすぐ反映されるよう、キャッシュさせない
        .layer(SetResponseHeaderLayer::overriding(header::CACHE_CONTROL, HeaderValue::from_static("no-store")))
}

fn error(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "error": message.into() }))).into_response()
}

async fn status(State(s): State<AppState>) -> Json<serde_json::Value> {
    Json(json!({
        "app": "rust-ocr",
        "version": env!("CARGO_PKG_VERSION"),
        "engine": s.jobs.engine_status(),
        "formats": s.loaders.formats(),
        "defaults": JobOptions::default(),
        "max_upload_bytes": MAX_UPLOAD_BYTES,
    }))
}

/// multipart：`options`（JSON 文字列、省略可）と `file`（複数可）。
async fn create_job(State(s): State<AppState>, mut form: Multipart) -> Response {
    let mut files = Vec::new();
    let mut options = JobOptions::default();
    loop {
        let field = match form.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) => return error(StatusCode::BAD_REQUEST, format!("受け取りに失敗しました：{e}")),
        };
        match field.name() {
            Some("options") => {
                let text = field.text().await.unwrap_or_default();
                match serde_json::from_str(&text) {
                    Ok(o) => options = o,
                    Err(e) => return error(StatusCode::BAD_REQUEST, format!("設定の形式が正しくありません：{e}")),
                }
            }
            Some("file") => {
                let name = field.file_name().unwrap_or("名前なし").to_string();
                match field.bytes().await {
                    Ok(b) => files.push(IncomingFile { name, bytes: b.to_vec() }),
                    Err(e) => return error(StatusCode::BAD_REQUEST, format!("{name} を受け取れませんでした：{e}")),
                }
            }
            _ => {}
        }
    }
    if files.is_empty() {
        return error(StatusCode::BAD_REQUEST, "ファイルがありません");
    }
    let id = s.jobs.submit(files, options);
    Json(json!({ "id": id })).into_response()
}

async fn job(State(s): State<AppState>, Path(id): Path<u64>) -> Response {
    match s.jobs.snapshot(id) {
        Some(v) => Json(v).into_response(),
        None => error(StatusCode::NOT_FOUND, "この読み取りの記録は残っていません（アプリを再起動すると消えます）"),
    }
}

async fn cancel_job(State(s): State<AppState>, Path(id): Path<u64>) -> Response {
    if s.jobs.cancel(id) {
        Json(json!({ "ok": true })).into_response()
    } else {
        error(StatusCode::NOT_FOUND, "この読み取りの記録は残っていません")
    }
}

async fn page_image(State(s): State<AppState>, Path((id, file, page)): Path<(u64, usize, usize)>) -> Response {
    match s.jobs.preview(id, file, page) {
        Some(bytes) => ([(header::CONTENT_TYPE, "image/jpeg")], Body::from(bytes.as_ref().clone())).into_response(),
        None => error(StatusCode::NOT_FOUND, "画像がありません"),
    }
}

async fn shutdown(State(s): State<AppState>) -> Json<serde_json::Value> {
    s.shutdown.notify_one();
    Json(json!({ "ok": true }))
}
