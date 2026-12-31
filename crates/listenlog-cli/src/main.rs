#![forbid(unsafe_code)]

//! ListenLog command-line interface (`listenlog`).

mod cli;
mod commands;
mod logging;
mod progress;
#[cfg(feature = "tui")]
mod tui;

use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use clap::Parser;

use crate::cli::{Cli, Command};
use crate::commands::{CliError, RunContext};

fn main() -> ExitCode {
    let _ = dotenvy::dotenv();

    let interrupted = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&interrupted);
    let _ = ctrlc::set_handler(move || {
        flag.store(true, Ordering::SeqCst);
    });

    let parsed = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            let code = if err.use_stderr() { 2 } else { 0 };
            let _ = err.print();
            return ExitCode::from(code);
        }
    };

    let _log_guard = logging::init_logging(parsed.verbose);

    match run(parsed, interrupted) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(err.exit_code())
        }
    }
}

fn run(cli: Cli, interrupted: Arc<AtomicBool>) -> Result<(), CliError> {
    let ctx = RunContext::new(cli.db, cli.json, cli.quiet, cli.verbose, interrupted)?;
    match cli.command {
        Command::Import(ref args) => commands::import::run_import(&ctx, args),
        Command::Dedupe(ref args) => commands::dedupe::run_dedupe(&ctx, args),
        Command::Export(ref args) => commands::export_stats::run_export(&ctx, args),
        Command::Stats(ref args) => commands::export_stats::run_stats(&ctx, args),
        Command::Sync(ref args) => commands::sync::run_sync(&ctx, args),
        Command::Auth(ref args) => commands::auth::run_auth(&ctx, args),
        Command::Query(ref args) => commands::query_doctor::run_query(&ctx, args),
        Command::Doctor => commands::query_doctor::run_doctor(&ctx),
        Command::Tui => run_tui_dispatch(&ctx),
        Command::Serve(ref args) => commands::serve::run_serve(&ctx, args),
    }
}

fn run_tui_dispatch(ctx: &RunContext) -> Result<(), CliError> {
    #[cfg(feature = "tui")]
    {
        tui::run_tui(ctx)
    }
    #[cfg(not(feature = "tui"))]
    {
        let _ = ctx;
        Err(CliError::Validation(
            "listenlog was compiled without the `tui` feature".to_string(),
        ))
    }
}
