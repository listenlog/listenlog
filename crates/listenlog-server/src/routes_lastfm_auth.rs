use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use listenlog_core::SourceKind;
use listenlog_core::dto::{
    LastfmAuthFinishRequest, LastfmAuthFinishResponse, LastfmAuthStartRequest,
    LastfmAuthStartResponse, SyncCredentialsUpdate,
};
use listenlog_io::{
    DEFAULT_LASTFM_BASE_URL, exchange_lastfm_session, lastfm_authorize_url,
    request_lastfm_auth_token,
};

use crate::AppState;
use crate::error::ServerError;

/// `POST /api/v1/sync/lastfm/auth/start` — saves optional API key/secret and requests a Last.fm auth token.
pub async fn post_lastfm_auth_start(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LastfmAuthStartRequest>,
) -> Result<Json<LastfmAuthStartResponse>, ServerError> {
    let key_opt = req.api_key.filter(|s| !s.trim().is_empty());
    let secret_opt = req.api_secret.filter(|s| !s.trim().is_empty());
    if key_opt.is_some() || secret_opt.is_some() {
        state
            .credentials
            .update(&SyncCredentialsUpdate {
                source: SourceKind::Lastfm,
                account: None,
                base_url: None,
                api_key: key_opt,
                api_secret: secret_opt,
                session_key: None,
                token: None,
            })
            .map_err(|e| ServerError::BadRequest(e.to_string()))?;
    }

    let creds = state.credentials.load_effective()?;
    let api_key = creds.lastfm.api_key.as_deref().ok_or_else(|| {
        ServerError::BadRequest(
            "Last.fm API Key is required before starting authorization".to_string(),
        )
    })?;
    let api_secret = creds.lastfm.api_secret.as_deref().ok_or_else(|| {
        ServerError::BadRequest(
            "Last.fm API Secret is required to sign private-profile authorization".to_string(),
        )
    })?;

    let token = request_lastfm_auth_token(DEFAULT_LASTFM_BASE_URL, api_key, api_secret)
        .await
        .map_err(ServerError::from)?;
    let authorize_url = lastfm_authorize_url(api_key, &token);

    Ok(Json(LastfmAuthStartResponse {
        token,
        authorize_url,
    }))
}

/// `POST /api/v1/sync/lastfm/auth/finish` — exchanges the approved token and saves the session key server-side.
pub async fn post_lastfm_auth_finish(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LastfmAuthFinishRequest>,
) -> Result<Json<LastfmAuthFinishResponse>, ServerError> {
    let token = req.token.trim();
    if token.is_empty() {
        return Err(ServerError::BadRequest(
            "authorization token is required".to_string(),
        ));
    }

    let creds = state.credentials.load_effective()?;
    let api_key =
        creds.lastfm.api_key.as_deref().ok_or_else(|| {
            ServerError::BadRequest("Last.fm API Key is not configured".to_string())
        })?;
    let api_secret = creds.lastfm.api_secret.as_deref().ok_or_else(|| {
        ServerError::BadRequest("Last.fm API Secret is not configured".to_string())
    })?;

    let sess = exchange_lastfm_session(DEFAULT_LASTFM_BASE_URL, api_key, api_secret, token)
        .await
        .map_err(ServerError::from)?;

    state
        .credentials
        .update(&SyncCredentialsUpdate {
            source: SourceKind::Lastfm,
            account: Some(sess.username.clone()),
            base_url: None,
            api_key: None,
            api_secret: None,
            session_key: Some(sess.session_key),
            token: None,
        })
        .map_err(|e| ServerError::Internal(e.to_string()))?;

    Ok(Json(LastfmAuthFinishResponse {
        username: sess.username,
    }))
}
