use std::fmt::Write as _;

use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};

/// Authenticated Last.fm session returned by `auth.getSession`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub username: String,
    pub key: String,
    pub subscriber: bool,
}

/// Computes Last.fm's `api_sig`: lowercase 32-char hex MD5 over sorted `key + value` pairs
/// (excluding `format` and `callback`) concatenated with `api_secret`.
#[must_use]
pub fn compute_api_sig(params: &[(&str, String)], api_secret: &str) -> String {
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

/// Builds the browser URL where a user approves access for `token`.
#[must_use]
pub fn authorize_url(api_key: &str, token: &str) -> String {
    format!("https://www.last.fm/api/auth/?api_key={api_key}&token={token}")
}
