use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use http::Uri;
use listenlog_core::SourceKind;
use listenlog_core::dto::SyncCredentialsUpdate;
use serde::{Deserialize, Serialize};

use crate::error::IoError;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastfmCredentials {
    pub account: Option<String>,
    pub api_key: Option<String>,
    pub api_secret: Option<String>,
    pub session_key: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListenbrainzCredentials {
    pub account: Option<String>,
    pub token: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KoitoCredentials {
    pub account: Option<String>,
    pub base_url: Option<String>,
    pub token: Option<String>,
}

/// On-disk schema for `<db_dir>/credentials.toml` (`0600`, never stored in SQLite).
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialsFile {
    #[serde(default)]
    pub lastfm: LastfmCredentials,
    #[serde(default)]
    pub listenbrainz: ListenbrainzCredentials,
    #[serde(default)]
    pub koito: KoitoCredentials,
}

/// Thread-safe manager for sibling `0600` `<db_dir>/credentials.toml`.
pub struct CredentialsStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl CredentialsStore {
    #[must_use]
    pub fn for_db_path(db_path: &Path) -> Self {
        let dir = db_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        Self {
            path: dir.join("credentials.toml"),
            lock: Mutex::new(()),
        }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads `credentials.toml` merged with env vars (env vars always take precedence).
    pub fn load_effective(&self) -> Result<CredentialsFile, IoError> {
        let _guard = self
            .lock
            .lock()
            .map_err(|_| IoError::Api("credentials lock poisoned".to_string()))?;
        let mut creds = self.read_disk_locked()?;
        apply_env_overrides(&mut creds);
        Ok(creds)
    }

    /// Applies a partial `SyncCredentialsUpdate` (`None` preserves, `Some("")` clears)
    /// and persists atomically with `0o600` permissions at creation.
    pub fn update(&self, upd: &SyncCredentialsUpdate) -> Result<(), IoError> {
        if !matches!(
            upd.source,
            SourceKind::Lastfm | SourceKind::Listenbrainz | SourceKind::Koito
        ) {
            return Err(IoError::Api(format!(
                "source '{}' is not syncable",
                upd.source
            )));
        }
        if upd.source != SourceKind::Koito && upd.base_url.is_some() {
            return Err(IoError::Api(
                "base_url is only allowed for koito".to_string(),
            ));
        }
        if let Some(ref raw_url) = upd.base_url
            && !raw_url.trim().is_empty()
        {
            validate_koito_base_url(raw_url)?;
        }

        let _guard = self
            .lock
            .lock()
            .map_err(|_| IoError::Api("credentials lock poisoned".to_string()))?;
        let mut creds = self.read_disk_locked()?;
        match upd.source {
            SourceKind::Lastfm => {
                apply_opt(&mut creds.lastfm.account, &upd.account);
                apply_opt(&mut creds.lastfm.api_key, &upd.api_key);
                apply_opt(&mut creds.lastfm.api_secret, &upd.api_secret);
                apply_opt(&mut creds.lastfm.session_key, &upd.session_key);
            }
            SourceKind::Listenbrainz => {
                apply_opt(&mut creds.listenbrainz.account, &upd.account);
                apply_opt(&mut creds.listenbrainz.token, &upd.token);
            }
            SourceKind::Koito => {
                apply_opt(&mut creds.koito.account, &upd.account);
                apply_opt(&mut creds.koito.base_url, &upd.base_url);
                apply_opt(&mut creds.koito.token, &upd.token);
            }
            _ => {}
        }
        self.write_disk_atomic_locked(&creds)
    }

    fn read_disk_locked(&self) -> Result<CredentialsFile, IoError> {
        if !self.path.exists() {
            return Ok(CredentialsFile::default());
        }
        let raw = fs::read_to_string(&self.path)?;
        toml::from_str(&raw).map_err(|err| IoError::Api(format!("invalid credentials.toml: {err}")))
    }

    fn write_disk_atomic_locked(&self, creds: &CredentialsFile) -> Result<(), IoError> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let content = toml::to_string_pretty(creds)
            .map_err(|err| IoError::Api(format!("failed serializing credentials.toml: {err}")))?;
        let tmp_path = self
            .path
            .with_extension(format!("toml.tmp.{}", std::process::id()));
        let _ = fs::remove_file(&tmp_path);

        let mut opts = OpenOptions::new();
        opts.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp_path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, &self.path)?;
        Ok(())
    }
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

fn apply_opt(slot: &mut Option<String>, incoming: &Option<String>) {
    if let Some(val) = incoming {
        let trimmed = val.trim();
        if trimmed.is_empty() {
            *slot = None;
        } else {
            *slot = Some(trimmed.to_string());
        }
    }
}

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn apply_env_overrides(creds: &mut CredentialsFile) {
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
