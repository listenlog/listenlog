use std::fmt::Write as _;
use std::time::Duration;

use md5::{Digest, Md5};
use reqwest::blocking::Client;
use serde_json::Value;

use crate::error::IoError;

/// Authenticated Last.fm session returned by `auth.getSession`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastfmSession {
    pub username: String,
    pub session_key: String,
}

/// Computes Last.fm's `api_sig`: lowercase 32-char hex MD5 over sorted `key + value` pairs
/// (excluding `format` and `callback`) concatenated with `api_secret`.
#[must_use]
pub fn compute_lastfm_api_sig(params: &[(&str, String)], api_secret: &str) -> String {
    let mut sorted: Vec<(&str, &str)> = params
        .iter()
        .filter(|(k, _)| *k != "format" && *k != "callback")
        .map(|(k, v)| (*k, v.as_str()))
        .collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));

    let mut hasher = Md5::new();
    for (k, v) in sorted {
        hasher.update(k.as_bytes());
        hasher.update(v.as_bytes());
    }
    hasher.update(api_secret.as_bytes());

    let digest = hasher.finalize();
    let mut hex = String::with_capacity(32);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

/// Builds the browser URL where the user approves access for `token`.
#[must_use]
pub fn lastfm_authorize_url(api_key: &str, token: &str) -> String {
    format!("https://www.last.fm/api/auth/?api_key={api_key}&token={token}")
}

/// Step 1 of Last.fm desktop auth: calls `auth.getToken`.
pub fn request_lastfm_auth_token(
    base_url: &str,
    api_key: &str,
    api_secret: &str,
) -> Result<String, IoError> {
    let client = build_auth_client()?;
    let mut query = vec![
        ("method", "auth.getToken".to_string()),
        ("api_key", api_key.to_string()),
    ];
    let sig = compute_lastfm_api_sig(&query, api_secret);
    query.push(("api_sig", sig));
    query.push(("format", "json".to_string()));

    let json = send_auth_request(&client, base_url, &query)?;
    json.get("token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .ok_or_else(|| IoError::Api("Last.fm auth.getToken response missing token".to_string()))
}

/// Step 2 of Last.fm desktop auth: exchanges an approved `token` via `auth.getSession`.
pub fn exchange_lastfm_session(
    base_url: &str,
    api_key: &str,
    api_secret: &str,
    token: &str,
) -> Result<LastfmSession, IoError> {
    let client = build_auth_client()?;
    let mut query = vec![
        ("method", "auth.getSession".to_string()),
        ("api_key", api_key.to_string()),
        ("token", token.to_string()),
    ];
    let sig = compute_lastfm_api_sig(&query, api_secret);
    query.push(("api_sig", sig));
    query.push(("format", "json".to_string()));

    let json = send_auth_request(&client, base_url, &query)?;
    let session = json.get("session").ok_or_else(|| {
        IoError::Api("Last.fm auth.getSession response missing session object".to_string())
    })?;
    let username = session
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let session_key = session
        .get("key")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .ok_or_else(|| {
            IoError::Api("Last.fm auth.getSession response missing session.key".to_string())
        })?;

    Ok(LastfmSession {
        username,
        session_key,
    })
}

fn build_auth_client() -> Result<Client, IoError> {
    Client::builder()
        .user_agent(format!("listenlog/{}", listenlog_core::VERSION))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|err| IoError::Http(format!("failed to build HTTP client: {err}")))
}

fn send_auth_request(
    client: &Client,
    base_url: &str,
    query: &[(&str, String)],
) -> Result<Value, IoError> {
    let resp = client
        .get(base_url)
        .query(query)
        .send()
        .map_err(|err| IoError::Http(format!("Last.fm auth request failed: {err}")))?;
    let status = resp.status();
    let body = resp
        .bytes()
        .map_err(|err| IoError::Http(format!("failed reading Last.fm auth response: {err}")))?;

    let json: Value = serde_json::from_slice(&body)
        .map_err(|err| IoError::Api(format!("invalid Last.fm auth JSON (HTTP {status}): {err}")))?;

    if let Some(err_code) = json.get("error").and_then(Value::as_i64) {
        let err_msg = json
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("unknown Last.fm error");
        return Err(IoError::Api(format!(
            "Last.fm auth error {err_code}: {err_msg}"
        )));
    }
    if !status.is_success() {
        return Err(IoError::Api(format!("Last.fm auth HTTP {status}")));
    }

    Ok(json)
}

#[cfg(test)]
mod tests {
    use super::compute_lastfm_api_sig;

    #[test]
    fn api_sig_sorts_keys_excludes_format_and_hashes_md5() {
        // Known vector: "api_keymykeymethodauth.getTokenmysecret"
        let params = vec![
            ("method", "auth.getToken".to_string()),
            ("format", "json".to_string()),
            ("api_key", "mykey".to_string()),
        ];
        let sig = compute_lastfm_api_sig(&params, "mysecret");
        assert_eq!(sig.len(), 32);
        // Verify format parameter does not affect signature
        let without_format = vec![
            ("api_key", "mykey".to_string()),
            ("method", "auth.getToken".to_string()),
        ];
        assert_eq!(sig, compute_lastfm_api_sig(&without_format, "mysecret"));
    }
}
