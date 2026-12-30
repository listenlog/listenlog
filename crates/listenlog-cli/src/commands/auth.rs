use std::io::{self, Write};

use listenlog_io::{
    DEFAULT_LASTFM_BASE_URL, exchange_lastfm_session, lastfm_authorize_url,
    request_lastfm_auth_token,
};
use serde::Serialize;

use crate::cli::{AuthArgs, CliAuthProvider};
use crate::commands::{CliError, RunContext, emit_json};

#[derive(Debug, Serialize)]
struct AuthOutput {
    provider: &'static str,
    username: String,
    session_key: String,
}

pub fn run_auth(ctx: &RunContext, args: &AuthArgs) -> Result<(), CliError> {
    match args.provider {
        CliAuthProvider::Lastfm => run_lastfm_auth(ctx, args),
    }
}

fn run_lastfm_auth(ctx: &RunContext, args: &AuthArgs) -> Result<(), CliError> {
    let api_key = args
        .api_key
        .clone()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            CliError::Validation("Last.fm auth requires --api-key or LASTFM_API_KEY".to_string())
        })?;
    let api_secret = args
        .api_secret
        .clone()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            CliError::Validation(
                "Last.fm auth requires --api-secret or LASTFM_API_SECRET".to_string(),
            )
        })?;
    let base_url = args.base_url.as_deref().unwrap_or(DEFAULT_LASTFM_BASE_URL);

    let token = request_lastfm_auth_token(base_url, &api_key, &api_secret)?;
    let url = lastfm_authorize_url(&api_key, &token);

    eprintln!("1. Open this URL in your browser and click \"Yes, allow access\":");
    eprintln!("   {url}");
    eprint!("2. Press Enter here once you have approved access... ");
    let _ = io::stderr().flush();

    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .map_err(|err| CliError::Runtime(format!("failed reading stdin: {err}")))?;

    let session = exchange_lastfm_session(base_url, &api_key, &api_secret, &token)?;

    if ctx.json {
        emit_json(&AuthOutput {
            provider: "lastfm",
            username: session.username,
            session_key: session.session_key,
        })?;
    } else {
        println!("\nAuthenticated as Last.fm user: {}", session.username);
        println!("Add this line to your .env (session keys do not expire):");
        println!("LASTFM_SESSION_KEY={}", session.session_key);
    }

    Ok(())
}
