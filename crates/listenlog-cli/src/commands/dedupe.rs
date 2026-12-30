use listenlog_core::{DedupeConfig, OverrideAction};
use listenlog_store_sqlite::SqliteStore;

use crate::cli::{DedupeArgs, DedupeSubcommand, OverrideCommand};
use crate::commands::{CliError, RunContext, emit_json, fmt_count};

pub fn run_dedupe(ctx: &RunContext, args: &DedupeArgs) -> Result<(), CliError> {
    if let Some(DedupeSubcommand::Override(ref ov_args)) = args.action {
        return run_override(ctx, &ov_args.command);
    }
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
        fuzzy_enabled: args.fuzzy || stored.fuzzy_enabled,
        fuzzy_threshold: args.fuzzy_threshold.unwrap_or(stored.fuzzy_threshold),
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
    if !(0.0..=1.0).contains(&config.fuzzy_threshold) {
        return Err(CliError::Validation(
            "--fuzzy-threshold must be between 0.0 and 1.0".to_string(),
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
                let conf = sample
                    .confidence
                    .map(|c| format!(", conf={:.2}", c))
                    .unwrap_or_default();
                println!(
                    "  merged: {} - {} [{} <- {}, {}, delta={}s{conf}]",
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

fn run_override(ctx: &RunContext, cmd: &OverrideCommand) -> Result<(), CliError> {
    if !ctx.db_path.exists() {
        return Err(CliError::Runtime(format!(
            "database does not exist: {}",
            ctx.db_path.display()
        )));
    }
    let mut store = SqliteStore::open(&ctx.db_path)?;

    match *cmd {
        OverrideCommand::Merge {
            raw_event_id_a,
            raw_event_id_b,
        } => {
            if raw_event_id_a == raw_event_id_b {
                return Err(CliError::Validation(
                    "raw_event_id_a and raw_event_id_b must be distinct".to_string(),
                ));
            }
            let entry = store.upsert_dedupe_override(
                raw_event_id_a,
                raw_event_id_b,
                OverrideAction::ForceMerge,
            )?;
            let cfg = store.read_dedupe_config()?;
            let _ = store.run_dedupe(cfg, false, false, 0, &ctx.sink)?;
            ctx.sink.clear();
            if ctx.json {
                emit_json(&entry)?;
            } else if !ctx.quiet {
                println!(
                    "Saved force_merge override ({}, {}) and rebuilt library.",
                    entry.raw_event_id_a, entry.raw_event_id_b
                );
            }
        }
        OverrideCommand::Split {
            raw_event_id_a,
            raw_event_id_b,
        } => {
            if raw_event_id_a == raw_event_id_b {
                return Err(CliError::Validation(
                    "raw_event_id_a and raw_event_id_b must be distinct".to_string(),
                ));
            }
            let entry = store.upsert_dedupe_override(
                raw_event_id_a,
                raw_event_id_b,
                OverrideAction::ForceSplit,
            )?;
            let cfg = store.read_dedupe_config()?;
            let _ = store.run_dedupe(cfg, false, false, 0, &ctx.sink)?;
            ctx.sink.clear();
            if ctx.json {
                emit_json(&entry)?;
            } else if !ctx.quiet {
                println!(
                    "Saved force_split override ({}, {}) and rebuilt library.",
                    entry.raw_event_id_a, entry.raw_event_id_b
                );
            }
        }
        OverrideCommand::List => {
            let entries = store.list_dedupe_overrides()?;
            if ctx.json {
                emit_json(&entries)?;
            } else if !ctx.quiet {
                if entries.is_empty() {
                    println!("No manual deduplication overrides configured.");
                } else {
                    for e in &entries {
                        println!(
                            "  ({}, {}) -> {}",
                            e.raw_event_id_a, e.raw_event_id_b, e.action
                        );
                    }
                }
            }
        }
        OverrideCommand::Remove {
            raw_event_id_a,
            raw_event_id_b,
        } => {
            let removed = store.remove_dedupe_override(raw_event_id_a, raw_event_id_b)?;
            if removed {
                let cfg = store.read_dedupe_config()?;
                let _ = store.run_dedupe(cfg, false, false, 0, &ctx.sink)?;
                ctx.sink.clear();
            }
            if ctx.json {
                emit_json(&serde_json::json!({ "removed": removed }))?;
            } else if !ctx.quiet {
                if removed {
                    println!(
                        "Removed override ({raw_event_id_a}, {raw_event_id_b}) and rebuilt library."
                    );
                } else {
                    println!("No override found for ({raw_event_id_a}, {raw_event_id_b}).");
                }
            }
        }
    }

    Ok(())
}
