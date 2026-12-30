use listenlog_core::DedupeConfig;
use listenlog_store_sqlite::SqliteStore;

use crate::cli::DedupeArgs;
use crate::commands::{CliError, RunContext, emit_json, fmt_count};

pub fn run_dedupe(ctx: &RunContext, args: &DedupeArgs) -> Result<(), CliError> {
    if args.save_defaults && args.dry_run {
        return Err(CliError::Validation(
            "--save-defaults cannot be combined with --dry-run".to_string(),
        ));
    }

    if args.dry_run && !ctx.db_path.exists() {
        return Err(CliError::Runtime(format!(
            "database does not exist: {}",
            ctx.db_path.display()
        )));
    }

    let mut store = SqliteStore::open(&ctx.db_path)?;
    let stored = store.read_dedupe_config()?;
    let config = DedupeConfig {
        window_secs: args.window_secs.unwrap_or(stored.window_secs),
        grace_secs: args.grace_secs.unwrap_or(stored.grace_secs),
        same_source_secs: args.same_source_secs.unwrap_or(stored.same_source_secs),
        coalesce_paused_secs: args
            .coalesce_paused_secs
            .unwrap_or(stored.coalesce_paused_secs),
    };

    if config.window_secs < 0
        || config.grace_secs < 0
        || config.same_source_secs < 0
        || config.coalesce_paused_secs < 0
    {
        return Err(CliError::Validation(
            "dedupe threshold flags must be non-negative".to_string(),
        ));
    }

    let report = store.run_dedupe(
        config,
        args.dry_run,
        args.save_defaults,
        args.show_samples,
        &ctx.sink,
    )?;
    ctx.sink.clear();
    tracing::info!(
        raw = report.raw_events_scanned,
        canonical = report.canonical_listens,
        merged = report.duplicates_merged,
        dry_run = report.dry_run,
        "dedupe finished"
    );

    if ctx.json {
        emit_json(&report)?;
    } else if !ctx.quiet {
        let mode = if report.dry_run { " (dry-run)" } else { "" };
        if ctx.verbose {
            println!(
                "Dedupe{mode}: raw={}, canonical={}, merged={} (window={}s, grace={}s, same_source={}s, coalesce_paused={}s)",
                fmt_count(report.raw_events_scanned),
                fmt_count(report.canonical_listens),
                fmt_count(report.duplicates_merged),
                config.window_secs,
                config.grace_secs,
                config.same_source_secs,
                config.coalesce_paused_secs
            );
            if report.defaults_saved {
                println!("Saved defaults to db_meta.");
            }
            for sample in &report.samples {
                println!(
                    "  merged: {} - {} [{} <- {}, {}, delta={}s]",
                    sample.artist,
                    sample.track,
                    sample.primary_source,
                    sample.merged_source,
                    sample.match_reason,
                    sample.delta_secs
                );
            }
        } else {
            println!(
                "Library deduplicated{mode}: {} unique listens ({} duplicates merged)",
                fmt_count(report.canonical_listens),
                fmt_count(report.duplicates_merged)
            );
            if report.defaults_saved {
                println!("Saved new deduplication defaults.");
            }
            for sample in &report.samples {
                println!(
                    "  merged: {} — {} ({} + {})",
                    sample.artist, sample.track, sample.primary_source, sample.merged_source
                );
            }
        }
    }

    Ok(())
}
