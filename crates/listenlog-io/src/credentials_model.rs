use listenlog_core::SourceKind;
use serde::{Deserialize, Serialize};

use crate::credentials_validate::{default_connection_id, extract_host};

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

/// Named remote service connection stored in `[[connections]]` inside `credentials.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionCredentials {
    pub id: String,
    pub source: SourceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_secret: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

impl ConnectionCredentials {
    #[must_use]
    pub fn empty(id: String, source: SourceKind) -> Self {
        Self {
            id,
            source,
            label: None,
            account: None,
            base_url: None,
            api_key: None,
            api_secret: None,
            session_key: None,
            token: None,
        }
    }

    #[must_use]
    pub fn is_configured(&self) -> bool {
        match self.source {
            SourceKind::Lastfm => self.api_key.is_some() && self.account.is_some(),
            SourceKind::Listenbrainz => self.account.is_some(),
            SourceKind::Koito => self.base_url.is_some() && self.account.is_some(),
            _ => false,
        }
    }

    /// Canonical `sync_state.account` key matching `SyncService::account_key()`.
    #[must_use]
    pub fn sync_account_key(&self) -> Option<String> {
        let user = self.account.as_deref()?;
        match self.source {
            SourceKind::Koito => {
                let url = self.base_url.as_deref()?;
                Some(format!("{user}@{}", extract_host(url)))
            }
            _ => Some(user.to_string()),
        }
    }
}

/// On-disk schema for `<db_dir>/credentials.toml` (`0600`, never stored in SQLite).
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialsFile {
    #[serde(default)]
    pub connections: Vec<ConnectionCredentials>,
    #[serde(default)]
    pub lastfm: LastfmCredentials,
    #[serde(default)]
    pub listenbrainz: ListenbrainzCredentials,
    #[serde(default)]
    pub koito: KoitoCredentials,
}

impl CredentialsFile {
    /// Returns all active connections, including any non-empty legacy/env sections.
    #[must_use]
    pub fn effective_connections(&self) -> Vec<ConnectionCredentials> {
        let mut out: Vec<ConnectionCredentials> = self
            .connections
            .iter()
            .cloned()
            .map(|mut c| {
                if c.source == SourceKind::Lastfm {
                    if c.api_key.is_none() {
                        c.api_key = self.lastfm.api_key.clone();
                    }
                    if c.api_secret.is_none() {
                        c.api_secret = self.lastfm.api_secret.clone();
                    }
                }
                c
            })
            .collect();

        for src in [
            SourceKind::Lastfm,
            SourceKind::Listenbrainz,
            SourceKind::Koito,
        ] {
            let def_id = default_connection_id(src);
            if out.iter().any(|c| c.id == def_id) {
                continue;
            }
            if let Some(legacy) = self.legacy_as_connection(src) {
                out.push(legacy);
            }
        }
        out
    }

    #[must_use]
    pub fn find_connection(&self, id: &str) -> Option<ConnectionCredentials> {
        self.effective_connections()
            .into_iter()
            .find(|c| c.id == id)
    }

    #[must_use]
    pub fn find_by_source(&self, source: SourceKind) -> Option<ConnectionCredentials> {
        self.effective_connections()
            .into_iter()
            .find(|c| c.source == source)
    }

    pub(crate) fn legacy_as_connection(&self, source: SourceKind) -> Option<ConnectionCredentials> {
        let id = default_connection_id(source);
        match source {
            SourceKind::Lastfm => {
                let l = &self.lastfm;
                if l.account.is_none()
                    && l.api_key.is_none()
                    && l.api_secret.is_none()
                    && l.session_key.is_none()
                {
                    return None;
                }
                Some(ConnectionCredentials {
                    id,
                    source,
                    label: None,
                    account: l.account.clone(),
                    base_url: None,
                    api_key: l.api_key.clone(),
                    api_secret: l.api_secret.clone(),
                    session_key: l.session_key.clone(),
                    token: None,
                })
            }
            SourceKind::Listenbrainz => {
                let l = &self.listenbrainz;
                if l.account.is_none() && l.token.is_none() {
                    return None;
                }
                Some(ConnectionCredentials {
                    id,
                    source,
                    label: None,
                    account: l.account.clone(),
                    base_url: None,
                    api_key: None,
                    api_secret: None,
                    session_key: None,
                    token: l.token.clone(),
                })
            }
            SourceKind::Koito => {
                let k = &self.koito;
                if k.account.is_none() && k.base_url.is_none() && k.token.is_none() {
                    return None;
                }
                Some(ConnectionCredentials {
                    id,
                    source,
                    label: None,
                    account: k.account.clone(),
                    base_url: k.base_url.clone(),
                    api_key: None,
                    api_secret: None,
                    session_key: None,
                    token: k.token.clone(),
                })
            }
            _ => None,
        }
    }

    pub(crate) fn clear_legacy(&mut self, source: SourceKind) -> bool {
        match source {
            SourceKind::Lastfm => {
                let had = self.lastfm != LastfmCredentials::default();
                self.lastfm = LastfmCredentials::default();
                had
            }
            SourceKind::Listenbrainz => {
                let had = self.listenbrainz != ListenbrainzCredentials::default();
                self.listenbrainz = ListenbrainzCredentials::default();
                had
            }
            SourceKind::Koito => {
                let had = self.koito != KoitoCredentials::default();
                self.koito = KoitoCredentials::default();
                had
            }
            _ => false,
        }
    }
}
