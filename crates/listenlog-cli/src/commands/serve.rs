use std::net::SocketAddr;

use clap::Args;

use crate::commands::{CliError, RunContext};

#[derive(Debug, Args)]
pub struct ServeArgs {
    /// Bind address (default: 127.0.0.1:8787)
    #[arg(long, default_value = "127.0.0.1:8787")]
    pub bind: SocketAddr,

    /// Enable ListenBrainz-compatible /1/submit-listens and /1/validate-token endpoints
    #[arg(long)]
    pub enable_scrobble_api: bool,

    /// Debounce window (seconds) for live scrobble deduplication (default: 3; max-wait: 15)
    #[arg(long, default_value_t = 3)]
    pub scrobble_dedupe_debounce_secs: u64,

    /// Disable embedded Web Console SPA (headless API/scrobbler mode)
    #[arg(long)]
    pub no_ui: bool,

    /// Explicit allowed CORS origin with credentials for a decoupled frontend
    #[arg(long, env = "LISTENLOG_CORS_ORIGIN")]
    pub cors_origin: Option<String>,

    /// Trust X-Forwarded-Proto: https from a reverse proxy when setting Secure session cookies
    #[arg(long)]
    pub trust_proxy: bool,

    /// Maximum multipart upload size in MiB for POST /api/v1/imports
    #[arg(long, default_value_t = 256)]
    pub max_upload_mb: u64,

    /// Allow unauthenticated non-loopback bind without LISTENLOG_API_TOKEN
    #[arg(long)]
    pub unsafe_no_auth: bool,
}

#[cfg(feature = "server")]
pub fn run_serve(ctx: &RunContext, args: &ServeArgs) -> Result<(), CliError> {
    let config = listenlog_server::ServerConfig {
        db_path: ctx.db_path.clone(),
        bind: args.bind,
        enable_scrobble_api: args.enable_scrobble_api,
        scrobble_dedupe_debounce_secs: args.scrobble_dedupe_debounce_secs,
        no_ui: args.no_ui,
        cors_origin: args.cors_origin.clone().filter(|s| !s.trim().is_empty()),
        trust_proxy: args.trust_proxy,
        max_upload_mb: args.max_upload_mb,
        unsafe_no_auth: args.unsafe_no_auth,
        api_token: std::env::var("LISTENLOG_API_TOKEN")
            .ok()
            .filter(|s| !s.trim().is_empty()),
        scrobble_token: std::env::var("LISTENLOG_SCROBBLE_TOKEN")
            .ok()
            .filter(|s| !s.trim().is_empty()),
        scrobble_user: std::env::var("LISTENLOG_SCROBBLE_USER")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "listenlog".to_string()),
    };

    config.validate().map_err(CliError::Validation)?;

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|err| CliError::Runtime(format!("failed starting server runtime: {err}")))?;

    if !ctx.quiet {
        eprintln!(
            "ListenLog server listening on http://{} (db: {})",
            config.bind,
            config.db_path.display()
        );
    }

    let res = rt
        .block_on(listenlog_server::serve(
            config,
            std::sync::Arc::clone(&ctx.interrupted),
        ))
        .map_err(CliError::Runtime);
    rt.shutdown_timeout(std::time::Duration::from_millis(500));
    res
}

#[cfg(not(feature = "server"))]
pub fn run_serve(_ctx: &RunContext, _args: &ServeArgs) -> Result<(), CliError> {
    Err(CliError::Validation(
        "listenlog was compiled without the `server` feature".to_string(),
    ))
}
