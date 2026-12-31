use std::net::SocketAddr;
use std::path::PathBuf;

use http::Uri;

/// Configuration for `listenlog-server` (`listenlog serve`).
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub db_path: PathBuf,
    pub bind: SocketAddr,
    pub enable_scrobble_api: bool,
    pub scrobble_dedupe_debounce_secs: u64,
    pub no_ui: bool,
    pub cors_origin: Option<String>,
    pub trust_proxy: bool,
    pub max_upload_mb: u64,
    pub unsafe_no_auth: bool,
    pub api_token: Option<String>,
    pub scrobble_token: Option<String>,
    pub scrobble_user: String,
}

impl ServerConfig {
    #[must_use]
    pub fn is_loopback(&self) -> bool {
        self.bind.ip().is_loopback()
    }

    /// True whenever `LISTENLOG_API_TOKEN` is set OR bind is non-loopback (unless `--unsafe-no-auth`).
    #[must_use]
    pub fn requires_auth(&self) -> bool {
        if self.api_token.as_deref().is_some_and(|t| !t.is_empty()) {
            return true;
        }
        !self.is_loopback() && !self.unsafe_no_auth
    }

    /// True when `--cors-origin` is configured with an `https://` origin (cross-site cookie mode).
    #[must_use]
    pub fn is_cross_site_https_cors(&self) -> bool {
        self.cors_origin
            .as_deref()
            .is_some_and(|o| o.starts_with("https://"))
    }

    /// Validates fail-closed startup invariants (SPEC-API §1 & ADR-0008).
    pub fn validate(&self) -> Result<(), String> {
        let has_api_token = self.api_token.as_deref().is_some_and(|t| !t.is_empty());
        if !self.is_loopback() && !has_api_token && !self.unsafe_no_auth {
            return Err(
                "non-loopback --bind requires LISTENLOG_API_TOKEN (or explicit --unsafe-no-auth)"
                    .to_string(),
            );
        }
        let has_scrobble_token = self
            .scrobble_token
            .as_deref()
            .is_some_and(|t| !t.is_empty());
        if self.enable_scrobble_api && !has_scrobble_token {
            return Err(
                "--enable-scrobble-api requires LISTENLOG_SCROBBLE_TOKEN to be set".to_string(),
            );
        }
        if let Some(ref origin) = self.cors_origin {
            let uri: Uri = origin
                .parse()
                .map_err(|_| format!("invalid --cors-origin: '{origin}'"))?;
            let scheme = uri.scheme_str().unwrap_or("");
            if (scheme != "http" && scheme != "https") || uri.authority().is_none() {
                return Err(format!(
                    "--cors-origin must be an http:// or https:// origin, got '{origin}'"
                ));
            }
        }
        if self.max_upload_mb == 0 {
            return Err("--max-upload-mb must be >= 1".to_string());
        }
        Ok(())
    }
}
