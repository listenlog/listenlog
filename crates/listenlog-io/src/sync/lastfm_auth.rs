use lastfm_api::Client;

use crate::error::IoError;
use crate::sync::lastfm::map_lastfm_err;

pub use lastfm_api::{
    authorize_url as lastfm_authorize_url, compute_api_sig as compute_lastfm_api_sig,
};

/// Authenticated Last.fm session returned by `auth.getSession`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastfmSession {
    pub username: String,
    pub session_key: String,
}

/// Step 1 of Last.fm desktop auth: calls `auth.getToken`.
pub async fn request_lastfm_auth_token(
    base_url: &str,
    api_key: &str,
    api_secret: &str,
) -> Result<String, IoError> {
    let client = Client::builder(api_key)
        .api_secret(api_secret)
        .base_url(base_url)
        .user_agent(format!("listenlog/{}", listenlog_core::VERSION))
        .build()
        .map_err(map_lastfm_err)?;
    client.auth_get_token().await.map_err(map_lastfm_err)
}

/// Step 2 of Last.fm desktop auth: exchanges an approved `token` via `auth.getSession`.
pub async fn exchange_lastfm_session(
    base_url: &str,
    api_key: &str,
    api_secret: &str,
    token: &str,
) -> Result<LastfmSession, IoError> {
    let client = Client::builder(api_key)
        .api_secret(api_secret)
        .base_url(base_url)
        .user_agent(format!("listenlog/{}", listenlog_core::VERSION))
        .build()
        .map_err(map_lastfm_err)?;
    let sess = client
        .auth_get_session(token)
        .await
        .map_err(map_lastfm_err)?;
    Ok(LastfmSession {
        username: sess.username,
        session_key: sess.key,
    })
}
