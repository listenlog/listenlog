use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use axum::Json;
use axum::extract::{Request, State};
use axum::http::header::{self, HeaderValue};
use axum::http::uri::Authority;
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use listenlog_core::dto::AuthSessionRequest;
use subtle::ConstantTimeEq;

use crate::AppState;
use crate::config::ServerConfig;
use crate::error::ServerError;

pub const SESSION_COOKIE_NAME: &str = "listenlog_session";
const SESSION_DERIVE_CONTEXT: &str = "listenlog-session-cookie-v1";

/// Request extension indicating whether the caller is authenticated (or on unauthenticated loopback).
#[derive(Debug, Clone, Copy)]
pub struct CallerAuth {
    pub privileged: bool,
}

/// Derives a deterministic, stateless BLAKE3 session digest from `LISTENLOG_API_TOKEN`.
#[must_use]
pub fn session_cookie_digest(token: &str) -> String {
    let key = blake3::derive_key(SESSION_DERIVE_CONTEXT, token.as_bytes());
    let mut hex = String::with_capacity(64);
    for b in key {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

#[must_use]
pub fn ct_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    bool::from(ab.ct_eq(bb))
}

/// Authentication, loopback `Host`, and CSRF/CORS `Origin` middleware for `/api/v1/*`.
pub async fn api_auth_middleware(
    State(state): State<Arc<AppState>>,
    mut req: Request,
    next: Next,
) -> Result<Response, ServerError> {
    let path = req.uri().path().to_string();
    let method = req.method().clone();
    let is_mutating = matches!(
        method,
        Method::POST | Method::PUT | Method::DELETE | Method::PATCH
    );

    if !state.config.requires_auth() {
        // Unauthenticated loopback mode: validate RFC 3986 Host + fail-closed Origin/Sec-Fetch-Site.
        if state.config.is_loopback() {
            validate_loopback_host(&req)?;
            if is_mutating {
                validate_loopback_csrf(&req, state.config.cors_origin.as_deref())?;
            }
        }
        req.extensions_mut().insert(CallerAuth { privileged: true });
        return Ok(next.run(req).await);
    }

    let expected_token = state.config.api_token.as_deref().unwrap_or("");
    let expected_digest = session_cookie_digest(expected_token);
    let authed = check_bearer_or_cookie(&req, expected_token, &expected_digest);

    if (path == "/health" || path == "/api/v1/health") && method == Method::GET {
        req.extensions_mut()
            .insert(CallerAuth { privileged: authed });
        return Ok(next.run(req).await);
    }
    if (path == "/auth/session" || path == "/api/v1/auth/session") && method == Method::POST {
        req.extensions_mut()
            .insert(CallerAuth { privileged: authed });
        return Ok(next.run(req).await);
    }

    if !authed {
        return Err(ServerError::Unauthorized(
            "authentication required".to_string(),
        ));
    }

    if is_mutating && state.config.is_cross_site_https_cors() {
        let expected_origin = state.config.cors_origin.as_deref().unwrap_or("");
        let req_origin = header_str(&req, header::ORIGIN);
        if req_origin != Some(expected_origin) {
            return Err(ServerError::Forbidden(
                "cross-site mutation requires matching Origin header".to_string(),
            ));
        }
    }

    req.extensions_mut().insert(CallerAuth { privileged: true });
    Ok(next.run(req).await)
}

/// `POST /api/v1/auth/session` — exchanges `LISTENLOG_API_TOKEN` for `listenlog_session` cookie.
pub async fn create_session(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(payload): Json<AuthSessionRequest>,
) -> Result<Response, ServerError> {
    let Some(ref expected) = state.config.api_token else {
        return Err(ServerError::BadRequest(
            "server is running without LISTENLOG_API_TOKEN".to_string(),
        ));
    };
    if !ct_eq(&payload.token, expected) {
        let failures = state.auth_failures.fetch_add(1, Ordering::Relaxed) + 1;
        let delay_ms = (u64::from(failures.min(6)) * 150).min(1_000);
        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        return Err(ServerError::Unauthorized("invalid API token".to_string()));
    }
    state.auth_failures.store(0, Ordering::Relaxed);

    let digest = session_cookie_digest(expected);
    let cookie = build_session_cookie(&state.config, &headers, &digest, false);
    let mut resp = StatusCode::NO_CONTENT.into_response();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    Ok(resp)
}

/// `DELETE /api/v1/auth/session` — clears `listenlog_session` cookie.
pub async fn delete_session(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    let cookie = build_session_cookie(&state.config, &headers, "", true);
    let mut resp = StatusCode::NO_CONTENT.into_response();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    resp
}

fn build_session_cookie(
    cfg: &ServerConfig,
    headers: &axum::http::HeaderMap,
    value: &str,
    clear: bool,
) -> String {
    let is_https_proxy = cfg.trust_proxy
        && headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("https"));
    let cross_site = cfg.is_cross_site_https_cors();
    let same_site = if cross_site { "None" } else { "Strict" };
    let secure = if cross_site || is_https_proxy {
        "; Secure"
    } else {
        ""
    };
    let max_age = if clear { "; Max-Age=0" } else { "" };
    format!(
        "{SESSION_COOKIE_NAME}={value}; Path=/api/v1; HttpOnly; SameSite={same_site}{secure}{max_age}"
    )
}

fn check_bearer_or_cookie(req: &Request, expected_token: &str, expected_digest: &str) -> bool {
    if let Some(auth) = header_str(req, header::AUTHORIZATION)
        && let Some(bearer) = auth.strip_prefix("Bearer ")
        && ct_eq(bearer.trim(), expected_token)
    {
        return true;
    }
    if let Some(cookie_hdr) = header_str(req, header::COOKIE) {
        for part in cookie_hdr.split(';') {
            if let Some((k, v)) = part.trim().split_once('=')
                && k.trim() == SESSION_COOKIE_NAME
                && ct_eq(v.trim(), expected_digest)
            {
                return true;
            }
        }
    }
    false
}

fn validate_loopback_host(req: &Request) -> Result<(), ServerError> {
    let Some(host_raw) = header_str(req, header::HOST) else {
        return Err(ServerError::Forbidden("missing Host header".to_string()));
    };
    let authority: Authority = host_raw
        .parse()
        .map_err(|_| ServerError::Forbidden("invalid Host header".to_string()))?;
    let host = authority.host();
    if matches!(host, "localhost" | "127.0.0.1" | "[::1]" | "::1") {
        Ok(())
    } else {
        Err(ServerError::Forbidden(format!(
            "Host '{host}' rejected on unauthenticated loopback bind"
        )))
    }
}

fn validate_loopback_csrf(req: &Request, cors_origin: Option<&str>) -> Result<(), ServerError> {
    if let Some(sec_fetch) = req
        .headers()
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        && sec_fetch.eq_ignore_ascii_case("same-origin")
    {
        return Ok(());
    }
    if let Some(origin) = header_str(req, header::ORIGIN) {
        if cors_origin.is_some_and(|allowed| allowed == origin) {
            return Ok(());
        }
        if let Ok(uri) = origin.parse::<http::Uri>()
            && let Some(host) = uri.host()
            && matches!(host, "localhost" | "127.0.0.1" | "[::1]" | "::1")
        {
            return Ok(());
        }
        return Err(ServerError::Forbidden(
            "cross-origin mutation rejected on loopback".to_string(),
        ));
    }
    Err(ServerError::Forbidden(
        "mutating loopback request requires Origin or Sec-Fetch-Site: same-origin".to_string(),
    ))
}

fn header_str(req: &Request, name: header::HeaderName) -> Option<&str> {
    req.headers().get(name).and_then(|v| v.to_str().ok())
}

pub fn new_auth_failure_counter() -> AtomicU32 {
    AtomicU32::new(0)
}
