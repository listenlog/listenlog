use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use serde_json::Value;

use crate::auth::{Session, compute_api_sig};
use crate::error::LastfmError;
use crate::types::{
    DEFAULT_BASE_URL, RecentTracksPage, RecentTracksRequest, RetryConfig, UserInfo,
    check_json_error, parse_recent_tracks_page, parse_user_info,
};

/// Builder for the synchronous [`Client`].
#[derive(Debug, Clone)]
pub struct ClientBuilder {
    api_key: String,
    api_secret: Option<String>,
    session_key: Option<String>,
    base_url: String,
    user_agent: String,
    timeout: Duration,
    retry: RetryConfig,
}

impl ClientBuilder {
    #[must_use]
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            api_secret: None,
            session_key: None,
            base_url: DEFAULT_BASE_URL.to_string(),
            user_agent: format!("lastfm-api/{}", env!("CARGO_PKG_VERSION")),
            timeout: Duration::from_secs(30),
            retry: RetryConfig::default(),
        }
    }

    #[must_use]
    pub fn api_secret(mut self, secret: impl Into<String>) -> Self {
        self.api_secret = Some(secret.into());
        self
    }

    #[must_use]
    pub fn session_key(mut self, sk: impl Into<String>) -> Self {
        self.session_key = Some(sk.into());
        self
    }

    #[must_use]
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }

    #[must_use]
    pub fn user_agent(mut self, ua: impl Into<String>) -> Self {
        self.user_agent = ua.into();
        self
    }

    #[must_use]
    pub const fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    #[must_use]
    pub const fn retry(mut self, retry: RetryConfig) -> Self {
        self.retry = retry;
        self
    }

    pub fn build(self) -> Result<Client, LastfmError> {
        let http = reqwest::blocking::Client::builder()
            .user_agent(self.user_agent)
            .timeout(self.timeout)
            .build()
            .map_err(|err| LastfmError::Http(err.to_string()))?;

        Ok(Client {
            http,
            api_key: self.api_key,
            api_secret: self.api_secret,
            session_key: self.session_key,
            base_url: self.base_url,
            retry: self.retry,
            last_request: Arc::new(Mutex::new(None)),
        })
    }
}

/// Synchronous Last.fm API v2 client with Error 8/16/29 backoff and optional interrupt flag.
#[derive(Debug, Clone)]
pub struct Client {
    http: reqwest::blocking::Client,
    api_key: String,
    api_secret: Option<String>,
    session_key: Option<String>,
    base_url: String,
    retry: RetryConfig,
    last_request: Arc<Mutex<Option<Instant>>>,
}

impl Client {
    #[must_use]
    pub fn builder(api_key: impl Into<String>) -> ClientBuilder {
        ClientBuilder::new(api_key)
    }

    /// Calls `auth.getToken` (requires `api_secret`).
    pub fn auth_get_token(&self) -> Result<String, LastfmError> {
        let secret = self.api_secret.as_deref().ok_or_else(|| {
            LastfmError::InvalidResponse("auth.getToken requires api_secret".to_string())
        })?;
        let mut query = vec![
            ("method", "auth.getToken".to_string()),
            ("api_key", self.api_key.clone()),
        ];
        query.push(("api_sig", compute_api_sig(&query, secret)));
        query.push(("format", "json".to_string()));

        let body = self.send_with_retry(&query, false, None)?;
        let json: Value = serde_json::from_slice(&body)
            .map_err(|err| LastfmError::InvalidResponse(err.to_string()))?;
        json.get("token")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .ok_or_else(|| LastfmError::InvalidResponse("missing token".to_string()))
    }

    /// Calls `auth.getSession` to exchange an approved desktop token for a session key.
    pub fn auth_get_session(&self, token: &str) -> Result<Session, LastfmError> {
        let secret = self.api_secret.as_deref().ok_or_else(|| {
            LastfmError::InvalidResponse("auth.getSession requires api_secret".to_string())
        })?;
        let mut query = vec![
            ("method", "auth.getSession".to_string()),
            ("api_key", self.api_key.clone()),
            ("token", token.to_string()),
        ];
        query.push(("api_sig", compute_api_sig(&query, secret)));
        query.push(("format", "json".to_string()));

        let body = self.send_with_retry(&query, false, None)?;
        let json: Value = serde_json::from_slice(&body)
            .map_err(|err| LastfmError::InvalidResponse(err.to_string()))?;
        let sess = json
            .get("session")
            .ok_or_else(|| LastfmError::InvalidResponse("missing session object".to_string()))?;
        let key = sess
            .get("key")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .ok_or_else(|| LastfmError::InvalidResponse("missing session.key".to_string()))?;
        let username = sess
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let subscriber = sess.get("subscriber").and_then(Value::as_i64).unwrap_or(0) != 0;

        Ok(Session {
            username,
            key,
            subscriber,
        })
    }

    /// Calls `user.getRecentTracks` (signed when `api_secret` + `session_key` are configured).
    pub fn get_recent_tracks(
        &self,
        req: &RecentTracksRequest,
        interrupted: Option<&AtomicBool>,
    ) -> Result<RecentTracksPage, LastfmError> {
        let mut query = vec![
            ("method", "user.getRecentTracks".to_string()),
            ("user", req.user.clone()),
            ("api_key", self.api_key.clone()),
            ("limit", req.limit.to_string()),
            ("page", req.page.to_string()),
        ];
        if let Some(from) = req.from {
            query.push(("from", from.to_string()));
        }
        if let Some(to) = req.to {
            query.push(("to", to.to_string()));
        }
        if let (Some(secret), Some(sk)) = (self.api_secret.as_deref(), self.session_key.as_deref())
        {
            query.push(("sk", sk.to_string()));
            query.push(("api_sig", compute_api_sig(&query, secret)));
        }
        query.push(("format", "json".to_string()));

        let body = self.send_with_retry(&query, true, interrupted)?;
        parse_recent_tracks_page(body)
    }

    /// Calls `user.getInfo`.
    pub fn get_user_info(&self, user: &str) -> Result<UserInfo, LastfmError> {
        let query = vec![
            ("method", "user.getInfo".to_string()),
            ("user", user.to_string()),
            ("api_key", self.api_key.clone()),
            ("format", "json".to_string()),
        ];
        let body = self.send_with_retry(&query, true, None)?;
        parse_user_info(&body)
    }

    fn send_with_retry(
        &self,
        query: &[(&str, String)],
        pace: bool,
        interrupted: Option<&AtomicBool>,
    ) -> Result<Vec<u8>, LastfmError> {
        let mut attempt = 0u32;
        loop {
            if pace && self.retry.min_request_interval_ms > 0 && attempt == 0 {
                let wait = self.remaining_pace_delay();
                if !wait.is_zero() {
                    sleep_interruptible(wait, interrupted)?;
                }
            }
            self.mark_request_start();

            let resp = match self.http.get(&self.base_url).query(query).send() {
                Ok(r) => r,
                Err(_) if attempt < self.retry.max_retries => {
                    let delay = self
                        .retry
                        .initial_backoff_ms
                        .saturating_mul(1u64 << attempt.min(6));
                    sleep_interruptible(Duration::from_millis(delay), interrupted)?;
                    attempt += 1;
                    continue;
                }
                Err(err) => return Err(LastfmError::Http(err.to_string())),
            };

            let status = resp.status();
            let body = resp
                .bytes()
                .map_err(|err| LastfmError::Http(err.to_string()))?
                .to_vec();

            if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
                if attempt < self.retry.max_retries {
                    let delay = self
                        .retry
                        .initial_backoff_ms
                        .saturating_mul(1u64 << attempt.min(6));
                    sleep_interruptible(Duration::from_millis(delay), interrupted)?;
                    attempt += 1;
                    continue;
                }
                return Err(LastfmError::HttpStatus {
                    status: status.as_u16(),
                    message: format!("failed after {attempt} retries"),
                });
            }

            if let Some(err) = check_json_error(&body) {
                if let LastfmError::Api { code, .. } = &err
                    && LastfmError::is_retryable_code(*code)
                    && attempt < self.retry.max_retries
                {
                    let delay = self
                        .retry
                        .initial_backoff_ms
                        .saturating_mul(1u64 << attempt.min(6));
                    sleep_interruptible(Duration::from_millis(delay), interrupted)?;
                    attempt += 1;
                    continue;
                }
                return Err(err);
            }

            if !status.is_success() {
                return Err(LastfmError::HttpStatus {
                    status: status.as_u16(),
                    message: status
                        .canonical_reason()
                        .unwrap_or("HTTP error")
                        .to_string(),
                });
            }

            return Ok(body);
        }
    }

    fn remaining_pace_delay(&self) -> Duration {
        let min_gap = Duration::from_millis(self.retry.min_request_interval_ms);
        let Ok(guard) = self.last_request.lock() else {
            return Duration::ZERO;
        };
        guard
            .map(|last| min_gap.saturating_sub(last.elapsed()))
            .unwrap_or(Duration::ZERO)
    }

    fn mark_request_start(&self) {
        if let Ok(mut guard) = self.last_request.lock() {
            *guard = Some(Instant::now());
        }
    }
}

fn sleep_interruptible(
    duration: Duration,
    interrupted: Option<&AtomicBool>,
) -> Result<(), LastfmError> {
    let step = Duration::from_millis(50);
    let mut remaining = duration;
    while !remaining.is_zero() {
        if interrupted.is_some_and(|f| f.load(Ordering::SeqCst)) {
            return Err(LastfmError::Interrupted);
        }
        let chunk = remaining.min(step);
        std::thread::sleep(chunk);
        remaining = remaining.saturating_sub(chunk);
    }
    Ok(())
}
