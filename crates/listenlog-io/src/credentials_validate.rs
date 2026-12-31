use std::net::IpAddr;

use http::Uri;
use listenlog_core::SourceKind;

use crate::credentials::CredentialsFile;
use crate::error::IoError;

/// Default connection ID used when migrating legacy flat `[lastfm]`/`[listenbrainz]`/`[koito]` sections.
#[must_use]
pub fn default_connection_id(source: SourceKind) -> String {
    format!("default-{source}")
}

/// Validates a Koito `base_url`: requires `http://` or `https://` and blocks cloud metadata /
/// link-local targets (`169.254.0.0/16`, `fe80::/10`, `fd00:ec2::254`).
pub fn validate_koito_base_url(raw: &str) -> Result<(), IoError> {
    let uri: Uri = raw
        .trim()
        .parse()
        .map_err(|_| IoError::Api(format!("invalid koito base_url: '{raw}'")))?;
    let scheme = uri.scheme_str().unwrap_or("");
    if scheme != "http" && scheme != "https" {
        return Err(IoError::Api(
            "koito base_url must use http:// or https://".to_string(),
        ));
    }
    let host = uri
        .host()
        .ok_or_else(|| IoError::Api("koito base_url missing host".to_string()))?;
    let host_unbracketed = host.trim_start_matches('[').trim_end_matches(']');
    if host_unbracketed.eq_ignore_ascii_case("metadata.google.internal") {
        return Err(IoError::Api(
            "koito base_url cannot target cloud metadata host".to_string(),
        ));
    }
    if let Ok(ip) = host_unbracketed.parse::<IpAddr>() {
        let blocked = match ip {
            IpAddr::V4(v4) => v4.is_link_local(),
            IpAddr::V6(v6) => {
                let segs = v6.segments();
                let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
                let is_aws_imds = v6.to_string().eq_ignore_ascii_case("fd00:ec2::254");
                let is_v4_mapped_ll = v6.to_ipv4_mapped().is_some_and(|v4| v4.is_link_local());
                is_link_local || is_aws_imds || is_v4_mapped_ll
            }
        };
        if blocked {
            return Err(IoError::Api(
                "koito base_url cannot target link-local or cloud metadata IP".to_string(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn apply_opt(slot: &mut Option<String>, incoming: &Option<String>) {
    if let Some(val) = incoming {
        let trimmed = val.trim();
        if trimmed.is_empty() {
            *slot = None;
        } else {
            *slot = Some(trimmed.to_string());
        }
    }
}

pub(crate) fn apply_env_overrides(creds: &mut CredentialsFile) {
    if let Some(v) = env_non_empty("LASTFM_USER") {
        creds.lastfm.account = Some(v);
    }
    if let Some(v) = env_non_empty("LASTFM_API_KEY") {
        creds.lastfm.api_key = Some(v);
    }
    if let Some(v) = env_non_empty("LASTFM_API_SECRET") {
        creds.lastfm.api_secret = Some(v);
    }
    if let Some(v) = env_non_empty("LASTFM_SESSION_KEY") {
        creds.lastfm.session_key = Some(v);
    }
    if let Some(v) = env_non_empty("LISTENBRAINZ_USER") {
        creds.listenbrainz.account = Some(v);
    }
    if let Some(v) = env_non_empty("LISTENBRAINZ_TOKEN") {
        creds.listenbrainz.token = Some(v);
    }
    if let Some(v) = env_non_empty("KOITO_USER") {
        creds.koito.account = Some(v);
    }
    if let Some(v) = env_non_empty("KOITO_BASE_URL") {
        creds.koito.base_url = Some(v);
    }
    if let Some(v) = env_non_empty("KOITO_TOKEN") {
        creds.koito.token = Some(v);
    }
}

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(crate) fn extract_host(url: &str) -> String {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    without_scheme
        .split('/')
        .next()
        .unwrap_or(without_scheme)
        .to_string()
}
