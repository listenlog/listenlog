use std::sync::Arc;

use axum::Json;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use listenlog_core::dto::ApiError;
use serde_json::json;

use crate::AppState;

#[cfg(feature = "embed-ui")]
#[derive(rust_embed::RustEmbed)]
#[folder = "../../web/dist"]
struct WebAssets;

/// Fallback handler enforcing strict API/scrobbler JSON 404s and SPA `index.html` routing.
pub async fn fallback_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    let path = req.uri().path();

    if path.starts_with("/api/") || path == "/api" {
        return (
            StatusCode::NOT_FOUND,
            Json(ApiError {
                code: "not_found".to_string(),
                message: format!("API route '{path}' not found"),
                details: None,
            }),
        )
            .into_response();
    }

    if path.starts_with("/1/") || path == "/1" {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "code": 404, "error": "Not found" })),
        )
            .into_response();
    }

    if state.config.no_ui {
        return (
            StatusCode::NOT_FOUND,
            Json(ApiError {
                code: "ui_disabled".to_string(),
                message: "Web Console UI is disabled (--no-ui)".to_string(),
                details: None,
            }),
        )
            .into_response();
    }

    serve_embedded_ui(path)
}

#[cfg(feature = "embed-ui")]
fn serve_embedded_ui(path: &str) -> Response {
    use axum::body::Body;
    use axum::http::header;

    let trimmed = path.trim_start_matches('/');
    let candidate = if trimmed.is_empty() {
        "index.html"
    } else {
        trimmed
    };

    let (asset, name) = if let Some(found) = WebAssets::get(candidate) {
        (found, candidate)
    } else if let Some(index) = WebAssets::get("index.html") {
        (index, "index.html")
    } else {
        return (
            StatusCode::NOT_FOUND,
            Json(ApiError {
                code: "ui_missing".to_string(),
                message: "embedded web/dist/index.html not found".to_string(),
                details: None,
            }),
        )
            .into_response();
    };

    let mime = mime_guess::from_path(name).first_or_octet_stream();
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime.as_ref())
        .body(Body::from(asset.data.into_owned()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[cfg(not(feature = "embed-ui"))]
fn serve_embedded_ui(_path: &str) -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(ApiError {
            code: "ui_not_embedded".to_string(),
            message: "listenlog-server compiled without `embed-ui` feature".to_string(),
            details: None,
        }),
    )
        .into_response()
}
