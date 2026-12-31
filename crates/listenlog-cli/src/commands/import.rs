use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use listenlog_core::dto::{DedupeReport, ImportBatchReport};
use listenlog_io::{SourceHint, discover_input_files, parse_input_path};
use listenlog_store_sqlite::{MAX_REPORT_WARNINGS, SqliteStore};
use serde::Serialize;

use crate::cli::ImportArgs;
use crate::commands::{CliError, RunContext, emit_json, fmt_count};

#[derive(Debug, Serialize)]
struct ImportOutput {
    dry_run: bool,
    batches: Vec<ImportBatchReport>,
    dedupe: Option<DedupeReport>,
}

pub fn run_import(ctx: &RunContext, args: &ImportArgs) -> Result<(), CliError> {
    let started = Instant::now();
    let files = discover_input_files(&args.paths)?;
    if files.is_empty() {
        return Err(CliError::Validation(
            "no supported files found in input paths".to_string(),
        ));
    }

    tracing::info!(
        files = files.len(),
        dry_run = args.dry_run,
        "starting import"
    );

    let hint: SourceHint = args.source.into();
    let mut store = if args.dry_run {
        None
    } else {
        Some(SqliteStore::open(&ctx.db_path)?)
    };

    let mut batches = Vec::new();
    let mut had_failure = false;

    for file in files {
        ctx.check_interrupted()?;
        let origin = file.display().to_string();

        match parse_input_path(&file, hint, &ctx.sink) {
            Ok(parsed_batches) => {
                for parsed in parsed_batches {
                    ctx.check_interrupted()?;
                    if let Some(ref mut db) = store {
                        let report = db.record_import_batch(
                            parsed.source,
                            &parsed.origin,
                            &parsed.outcome.events,
                            parsed.outcome.skipped,
                            &parsed.outcome.warnings,
                            &ctx.sink,
                        )?;
                        batches.push(report);
                    } else {
                        let earliest_utc =
                            parsed.outcome.events.iter().map(|e| e.started_at_utc).min();
                        let latest_utc =
                            parsed.outcome.events.iter().map(|e| e.started_at_utc).max();
                        let warning_count = parsed.outcome.warnings.len() as u64;
                        batches.push(ImportBatchReport {
                            batch_id: None,
                            source: Some(parsed.source),
                            origin: parsed.origin,
                            events_read: parsed.outcome.events.len() as u64,
                            events_inserted: 0,
                            events_skipped: parsed.outcome.skipped,
                            warning_count,
                            warnings: parsed
                                .outcome
                                .warnings
                                .into_iter()
                                .take(MAX_REPORT_WARNINGS)
                                .collect(),
                            status: "dry_run".to_string(),
                            error: None,
                            earliest_utc,
                            latest_utc,
                            enabled: true,
                        });
                    }
                }
            }
            Err(err) => {
                had_failure = true;
                let msg = err.to_string();
                tracing::error!(origin = %origin, error = %msg, "file import failed");
                if let Some(ref mut db) = store {
                    let report = db.record_failed_batch(None, &origin, &msg)?;
                    batches.push(report);
                } else {
                    batches.push(ImportBatchReport {
                        batch_id: None,
                        source: None,
                        origin,
                        events_read: 0,
                        events_inserted: 0,
                        events_skipped: 0,
                        warning_count: 0,
                        warnings: Vec::new(),
                        status: "failed".to_string(),
                        error: Some(msg),
                        earliest_utc: None,
                        latest_utc: None,
                        enabled: true,
                    });
                }
                if args.fail_fast {
                    break;
                }
            }
        }
    }

    let dedupe = if !args.dry_run && !args.no_dedupe {
        if let Some(ref mut db) = store {
            let cfg = db.read_dedupe_config()?;
            Some(db.run_dedupe(cfg, false, false, 0, &ctx.sink)?)
        } else {
            None
        }
    } else {
        None
    };

    ctx.sink.clear();

    let elapsed_secs = started.elapsed().as_secs_f64();
    let total_read: u64 = batches.iter().map(|b| b.events_read).sum();
    let total_inserted: u64 = batches.iter().map(|b| b.events_inserted).sum();
    tracing::info!(
        batches = batches.len(),
        read = total_read,
        inserted = total_inserted,
        elapsed_ms = (elapsed_secs * 1000.0) as u64,
        "import finished"
    );

    let output = ImportOutput {
        dry_run: args.dry_run,
        batches,
        dedupe,
    };

    if ctx.json {
        emit_json(&output)?;
    } else if !ctx.quiet {
        print_import_summary(&output, elapsed_secs, ctx.verbose);
    }

    if had_failure {
        return Err(CliError::Runtime(
            "one or more files failed to import".to_string(),
        ));
    }
    Ok(())
}

fn print_import_summary(output: &ImportOutput, elapsed_secs: f64, verbose: bool) {
    let total_read: u64 = output.batches.iter().map(|b| b.events_read).sum();
    let total_inserted: u64 = output.batches.iter().map(|b| b.events_inserted).sum();
    let total_skipped: u64 = output.batches.iter().map(|b| b.events_skipped).sum();
    let total_warnings: u64 = output.batches.iter().map(|b| b.warning_count).sum();

    let mut by_archive: BTreeMap<String, (u64, u64, u64)> = BTreeMap::new();
    for b in &output.batches {
        let top = b.origin.split("::").next().unwrap_or(&b.origin);
        let name = Path::new(top)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(top)
            .to_string();
        let entry = by_archive.entry(name).or_default();
        entry.0 += 1;
        entry.1 += b.events_read;
        entry.2 += b.events_inserted;
    }

    if verbose {
        let rate = if elapsed_secs > 0.05 {
            (total_read as f64 / elapsed_secs).round() as u64
        } else {
            total_read
        };
        let mode = if output.dry_run { " (dry-run)" } else { "" };
        println!(
            "Imported {} batch(es){mode} in {elapsed_secs:.1}s: read={}, inserted={}, skipped={}, warnings={} ({} events/s)",
            output.batches.len(),
            fmt_count(total_read),
            fmt_count(total_inserted),
            fmt_count(total_skipped),
            fmt_count(total_warnings),
            fmt_count(rate)
        );
        if by_archive.len() > 1 {
            for (name, (count, read, inserted)) in by_archive {
                println!(
                    "  {name}: {count} file(s), read={}, inserted={}",
                    fmt_count(read),
                    fmt_count(inserted)
                );
            }
        }
        if let Some(ref d) = output.dedupe {
            println!(
                "Dedupe complete: raw={}, canonical={}, merged={}",
                fmt_count(d.raw_events_scanned),
                fmt_count(d.canonical_listens),
                fmt_count(d.duplicates_merged)
            );
        }
        return;
    }

    let archive_noun = if by_archive.len() == 1 {
        "file"
    } else {
        "files"
    };
    if output.dry_run {
        println!(
            "Dry run: found {} plays across {} {archive_noun} in {elapsed_secs:.1}s",
            fmt_count(total_read),
            by_archive.len()
        );
    } else if total_inserted == 0 {
        println!("Already up to date (0 new plays) in {elapsed_secs:.1}s");
    } else {
        println!(
            "Imported {} plays from {} {archive_noun} in {elapsed_secs:.1}s",
            fmt_count(total_inserted),
            by_archive.len()
        );
    }

    if by_archive.len() > 1 {
        for (name, (_, read, inserted)) in by_archive {
            let count = if output.dry_run { read } else { inserted };
            println!("  {name}: {} plays", fmt_count(count));
        }
    }

    if total_warnings > 0 {
        println!(
            "Note: {} malformed row(s) skipped (run with --verbose for details)",
            fmt_count(total_warnings)
        );
    }

    if let Some(ref d) = output.dedupe {
        println!(
            "Library ready: {} unique listens ({} duplicates merged)",
            fmt_count(d.canonical_listens),
            fmt_count(d.duplicates_merged)
        );
    }
}
