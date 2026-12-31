use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use listenlog_core::SourceKind;
use listenlog_core::dto::SyncCredentialsUpdate;

pub use crate::credentials_model::{
    ConnectionCredentials, CredentialsFile, KoitoCredentials, LastfmCredentials,
    ListenbrainzCredentials,
};
use crate::credentials_validate::{apply_env_overrides, apply_opt};
pub use crate::credentials_validate::{default_connection_id, validate_koito_base_url};
use crate::error::IoError;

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

    /// Upserts a named connection (or migrates the legacy default section) and persists `0o600`.
    pub fn upsert_connection(&self, upd: &SyncCredentialsUpdate) -> Result<String, IoError> {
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

        let target_id = upd
            .connection_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| default_connection_id(upd.source));

        let _guard = self
            .lock
            .lock()
            .map_err(|_| IoError::Api("credentials lock poisoned".to_string()))?;
        let mut creds = self.read_disk_locked()?;

        if !creds.connections.iter().any(|c| c.id == target_id) {
            let seed = if target_id == default_connection_id(upd.source) {
                let legacy = creds.legacy_as_connection(upd.source);
                creds.clear_legacy(upd.source);
                legacy
                    .unwrap_or_else(|| ConnectionCredentials::empty(target_id.clone(), upd.source))
            } else {
                ConnectionCredentials::empty(target_id.clone(), upd.source)
            };
            creds.connections.push(seed);
        }

        if let Some(conn) = creds.connections.iter_mut().find(|c| c.id == target_id) {
            conn.source = upd.source;
            apply_opt(&mut conn.label, &upd.label);
            apply_opt(&mut conn.account, &upd.account);
            if upd.source == SourceKind::Koito {
                apply_opt(&mut conn.base_url, &upd.base_url);
            }
            if upd.source == SourceKind::Lastfm {
                apply_opt(&mut conn.api_key, &upd.api_key);
                apply_opt(&mut conn.api_secret, &upd.api_secret);
                apply_opt(&mut conn.session_key, &upd.session_key);
            } else {
                apply_opt(&mut conn.token, &upd.token);
            }
        }
        self.write_disk_atomic_locked(&creds)?;
        Ok(target_id)
    }

    /// Applies a partial `SyncCredentialsUpdate` and persists atomically with `0o600`.
    pub fn update(&self, upd: &SyncCredentialsUpdate) -> Result<(), IoError> {
        self.upsert_connection(upd).map(|_| ())
    }

    /// Deletes a saved connection by ID (and clears matching legacy section if applicable).
    pub fn delete_connection(&self, id: &str) -> Result<bool, IoError> {
        let _guard = self
            .lock
            .lock()
            .map_err(|_| IoError::Api("credentials lock poisoned".to_string()))?;
        let mut creds = self.read_disk_locked()?;
        let before = creds.connections.len();
        creds.connections.retain(|c| c.id != id);
        let mut removed = creds.connections.len() != before;
        for src in [
            SourceKind::Lastfm,
            SourceKind::Listenbrainz,
            SourceKind::Koito,
        ] {
            if id == default_connection_id(src) && creds.clear_legacy(src) {
                removed = true;
            }
        }
        if removed {
            self.write_disk_atomic_locked(&creds)?;
        }
        Ok(removed)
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
