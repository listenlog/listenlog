use std::io::{self, Write};
use std::path::Path;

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

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| CliError::Runtime(format!("failed starting async runtime: {err}")))?;

    eprintln!("Requesting authorization token from Last.fm...");
    let token = rt.block_on(request_lastfm_auth_token(base_url, &api_key, &api_secret))?;
    let url = lastfm_authorize_url(&api_key, &token);

    eprintln!("1. Open this URL in your browser and click \"Yes, allow access\":");
    eprintln!("   {url}");
    eprint!("2. Press Enter here once you have approved access... ");
    let _ = io::stderr().flush();

    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .map_err(|err| CliError::Runtime(format!("failed reading stdin: {err}")))?;

    let session = rt.block_on(exchange_lastfm_session(
        base_url,
        &api_key,
        &api_secret,
        &token,
    ))?;

    if ctx.json {
        emit_json(&AuthOutput {
            provider: "lastfm",
            username: session.username,
            session_key: session.session_key,
        })?;
        return Ok(());
    }

    let dotenv_path = Path::new(".env");
    if dotenv_path.is_file() {
        upsert_env_var(dotenv_path, "LASTFM_SESSION_KEY", &session.session_key)?;
        println!("\nAuthenticated as Last.fm user: {}", session.username);
        println!("Saved LASTFM_SESSION_KEY to .env (not printed to console).");
        println!(
            "Run `listenlog sync lastfm --user {}` to sync your history.",
            session.username
        );
    } else {
        println!("\nAuthenticated as Last.fm user: {}", session.username);
        println!("Export this in your shell (session keys do not expire):");
        println!("export LASTFM_SESSION_KEY={}", session.session_key);
    }

    Ok(())
}

/// Updates `KEY=value` in place inside an existing `.env` file (preserving comments and other lines),
/// or appends it if not yet present, and enforces `0600` permissions on Unix.
fn upsert_env_var(path: &Path, key: &str, value: &str) -> Result<(), CliError> {
    let contents = std::fs::read_to_string(path)
        .map_err(|err| CliError::Runtime(format!("failed reading {}: {err}", path.display())))?;

    let prefix = format!("{key}=");
    let mut replaced = false;
    let mut lines: Vec<String> = contents
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            if trimmed.starts_with(&prefix) {
                replaced = true;
                format!("{key}={value}")
            } else {
                line.to_string()
            }
        })
        .collect();

    if !replaced {
        lines.push(format!("{key}={value}"));
    }

    let mut updated = lines.join("\n");
    updated.push('\n');

    std::fs::write(path, updated)
        .map_err(|err| CliError::Runtime(format!("failed writing {}: {err}", path.display())))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::upsert_env_var;

    #[test]
    fn upsert_env_var_updates_in_place_and_preserves_comments() {
        let dir = tempfile::tempdir().expect("tempdir");
        let env_path = dir.path().join(".env");
        std::fs::write(
            &env_path,
            "# Comment\nLASTFM_API_KEY=abc\nLASTFM_SESSION_KEY=\nKOITO_TOKEN=xyz\n",
        )
        .expect("write");

        upsert_env_var(&env_path, "LASTFM_SESSION_KEY", "sess123").expect("upsert");
        let after = std::fs::read_to_string(&env_path).expect("read");
        assert_eq!(
            after,
            "# Comment\nLASTFM_API_KEY=abc\nLASTFM_SESSION_KEY=sess123\nKOITO_TOKEN=xyz\n"
        );
    }

    #[test]
    fn upsert_env_var_appends_when_missing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let env_path = dir.path().join(".env");
        std::fs::write(&env_path, "LASTFM_API_KEY=abc\n").expect("write");

        upsert_env_var(&env_path, "LASTFM_SESSION_KEY", "sess999").expect("upsert");
        let after = std::fs::read_to_string(&env_path).expect("read");
        assert_eq!(after, "LASTFM_API_KEY=abc\nLASTFM_SESSION_KEY=sess999\n");
    }
}
