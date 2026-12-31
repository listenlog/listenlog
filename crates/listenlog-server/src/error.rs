use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use listenlog_core::dto::ApiError;

/// Unified HTTP error type for `/api/v1/*` handlers.
#[derive(Debug)]
pub enum ServerError {
    BadRequest(String),
    Unauthorized(String),
    Forbidden(String),
    NotFound(String),
    Conflict(String),
    PayloadTooLarge(String),
    Unprocessable(String),
    ServiceUnavailable { message: String, retry_after: u64 },
    Internal(String),
}

impl ServerError {
    fn status_and_code(&self) -> (StatusCode, &'static str, &str) {
        match self {
            Self::BadRequest(m) => (StatusCode::BAD_REQUEST, "bad_request", m),
            Self::Unauthorized(m) => (StatusCode::UNAUTHORIZED, "unauthorized", m),
            Self::Forbidden(m) => (StatusCode::FORBIDDEN, "forbidden", m),
            Self::NotFound(m) => (StatusCode::NOT_FOUND, "not_found", m),
            Self::Conflict(m) => (StatusCode::CONFLICT, "conflict", m),
            Self::PayloadTooLarge(m) => (StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large", m),
            Self::Unprocessable(m) => (StatusCode::UNPROCESSABLE_ENTITY, "unprocessable", m),
            Self::ServiceUnavailable { message, .. } => (
                StatusCode::SERVICE_UNAVAILABLE,
                "service_unavailable",
                message,
            ),
            Self::Internal(m) => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error", m),
        }
    }
}

impl IntoResponse for ServerError {
    fn into_response(self) -> Response {
        let retry_after = match self {
            Self::ServiceUnavailable { retry_after, .. } => Some(retry_after),
            _ => None,
        };
        let (status, code, message) = self.status_and_code();
        let body = ApiError {
            code: code.to_string(),
            message: message.to_string(),
            details: None,
        };
        let mut resp = (status, Json(body)).into_response();
        if let Some(secs) = retry_after
            && let Ok(val) = HeaderValue::from_str(&secs.to_string())
        {
            resp.headers_mut().insert(header::RETRY_AFTER, val);
        }
        resp
    }
}

impl From<listenlog_core::CoreError> for ServerError {
    fn from(err: listenlog_core::CoreError) -> Self {
        Self::BadRequest(err.to_string())
    }
}

impl From<listenlog_store_sqlite::StoreError> for ServerError {
    fn from(err: listenlog_store_sqlite::StoreError) -> Self {
        match err {
            listenlog_store_sqlite::StoreError::InvalidData(msg) => Self::BadRequest(msg),
            other => Self::Internal(other.to_string()),
        }
    }
}

impl From<listenlog_io::IoError> for ServerError {
    fn from(err: listenlog_io::IoError) -> Self {
        Self::Internal(err.to_string())
    }
}
