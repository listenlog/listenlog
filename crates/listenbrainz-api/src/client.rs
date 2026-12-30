use std::time::Duration;

use reqwest::StatusCode;

use crate::error::ListenBrainzError;
use crate::types::{
    DEFAULT_BASE_URL, ListensPage, ListensRequest, RetryConfig, SubmitListensRequest,
    ValidateTokenResponse, parse_listens_page, proactive_rate_limit_delay,
    retry_delay_from_headers,
};

/// Builder for the asynchronous ListenBrainz / Koito [`Client`].
#[derive(Debug, Clone)]
pub struct ClientBuilder {
    base_url: String,
    token: Option<String>,
    user_agent: String,
    timeout: Duration,
    retry: RetryConfig,
}

impl Default for ClientBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl ClientBuilder {
    #[must_use]
    pub fn new() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_string(),
            token: None,
            user_agent: format!("listenbrainz-api/{}", env!("CARGO_PKG_VERSION")),
            timeout: Duration::from_secs(30),
            retry: RetryConfig::default(),
        }
    }

    #[must_use]
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }

    #[must_use]
    pub fn token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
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

    pub fn build(self) -> Result<Client, ListenBrainzError> {
        let http = reqwest::Client::builder()
            .user_agent(self.user_agent)
            .timeout(self.timeout)
            .build()
            .map_err(|err| ListenBrainzError::Http(err.to_string()))?;

        Ok(Client {
            http,
            base_url: self.base_url.trim_end_matches('/').to_string(),
            token: self.token,
            retry: self.retry,
        })
    }
}

/// Asynchronous ListenBrainz / Koito API client with dynamic `X-RateLimit-*` throttling.
#[derive(Debug, Clone)]
pub struct Client {
    http: reqwest::Client,
    base_url: String,
    token: Option<String>,
    retry: RetryConfig,
}

impl Client {
    #[must_use]
    pub fn builder() -> ClientBuilder {
        ClientBuilder::new()
    }

    /// Calls `GET /1/user/{user}/listens`.
    pub async fn get_listens(
        &self,
        req: &ListensRequest,
    ) -> Result<ListensPage, ListenBrainzError> {
        let url = format!("{}/1/user/{}/listens", self.base_url, req.user);
        let mut query = vec![("count", req.count.to_string())];
        if let Some(mx) = req.max_ts {
            query.push(("max_ts", mx.to_string()));
        }
        if let Some(mn) = req.min_ts {
            query.push(("min_ts", mn.to_string()));
        }
        let body = self.send_get(&url, &query).await?;
        parse_listens_page(&body)
    }

    /// Calls `GET /1/validate-token`.
    pub async fn validate_token(&self) -> Result<ValidateTokenResponse, ListenBrainzError> {
        let url = format!("{}/1/validate-token", self.base_url);
        let body = self.send_get(&url, &[]).await?;
        serde_json::from_slice(&body)
            .map_err(|err| ListenBrainzError::InvalidResponse(err.to_string()))
    }

    /// Calls `POST /1/submit-listens` (requires `token` to be configured).
    pub async fn submit_listens(
        &self,
        req: &SubmitListensRequest,
    ) -> Result<(), ListenBrainzError> {
        let url = format!("{}/1/submit-listens", self.base_url);
        let payload =
            serde_json::to_vec(req).map_err(|err| ListenBrainzError::Serialize(err.to_string()))?;

        let mut attempt = 0u32;
        loop {
            let mut builder = self
                .http
                .post(&url)
                .header("Content-Type", "application/json")
                .body(payload.clone());
            if let Some(ref tok) = self.token
                && !tok.is_empty()
            {
                builder = builder.header("Authorization", format!("Token {tok}"));
            }

            let resp = match builder.send().await {
                Ok(r) => r,
                Err(_) if attempt < self.retry.max_retries => {
                    let wait = Duration::from_millis(
                        self.retry
                            .initial_backoff_ms
                            .saturating_mul(1u64 << attempt.min(6)),
                    );
                    tokio::time::sleep(wait).await;
                    attempt += 1;
                    continue;
                }
                Err(err) => return Err(ListenBrainzError::Http(err.to_string())),
            };

            let status = resp.status();
            let headers = resp.headers().clone();

            if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
                if attempt < self.retry.max_retries {
                    let wait =
                        retry_delay_from_headers(&headers, attempt, self.retry.initial_backoff_ms);
                    tokio::time::sleep(wait).await;
                    attempt += 1;
                    continue;
                }
                return Err(ListenBrainzError::Api {
                    status: status.as_u16(),
                    message: format!("failed after {attempt} retries"),
                });
            }

            if !status.is_success() {
                let text = resp.text().await.unwrap_or_default();
                return Err(ListenBrainzError::Api {
                    status: status.as_u16(),
                    message: text,
                });
            }

            if let Some(wait) = proactive_rate_limit_delay(&headers) {
                tokio::time::sleep(wait).await;
            }
            return Ok(());
        }
    }

    async fn send_get(
        &self,
        url: &str,
        query: &[(&str, String)],
    ) -> Result<Vec<u8>, ListenBrainzError> {
        let mut attempt = 0u32;
        loop {
            let mut builder = self.http.get(url).query(query);
            if let Some(ref tok) = self.token
                && !tok.is_empty()
            {
                builder = builder.header("Authorization", format!("Token {tok}"));
            }

            let resp = match builder.send().await {
                Ok(r) => r,
                Err(_) if attempt < self.retry.max_retries => {
                    let wait = Duration::from_millis(
                        self.retry
                            .initial_backoff_ms
                            .saturating_mul(1u64 << attempt.min(6)),
                    );
                    tokio::time::sleep(wait).await;
                    attempt += 1;
                    continue;
                }
                Err(err) => return Err(ListenBrainzError::Http(err.to_string())),
            };

            let status = resp.status();
            let headers = resp.headers().clone();
            let body = resp
                .bytes()
                .await
                .map_err(|err| ListenBrainzError::Http(err.to_string()))?
                .to_vec();

            if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
                if attempt < self.retry.max_retries {
                    let wait =
                        retry_delay_from_headers(&headers, attempt, self.retry.initial_backoff_ms);
                    tokio::time::sleep(wait).await;
                    attempt += 1;
                    continue;
                }
                return Err(ListenBrainzError::Api {
                    status: status.as_u16(),
                    message: format!("failed after {attempt} retries"),
                });
            }

            if !status.is_success() {
                return Err(ListenBrainzError::Api {
                    status: status.as_u16(),
                    message: String::from_utf8_lossy(&body).into_owned(),
                });
            }

            if let Some(wait) = proactive_rate_limit_delay(&headers) {
                tokio::time::sleep(wait).await;
            }
            return Ok(body);
        }
    }
}
