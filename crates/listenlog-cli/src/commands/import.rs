use std::time::Instant;

use listenlog_core::dto::{DedupeReport, ImportBatchReport};
use listenlog_io::{SourceHint, discover_input_files, parse_input_path};
use listenlog_store_sqlite::{MAX_REPORT_WARNINGS, SqliteStore};
use serde::Serialize;

use crate::cli::ImportArgs;
use crate::commands::{CliError, RunContext, emit_json};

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

        match parse_input_path(&file, hint, ctx.sink.as_ref()) {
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
                            ctx.sink.as_ref(),
                        )?;
                        batches.push(report);
                    } else {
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
                        });
                    }
                }
            }
            Err(err) => {
                had_failure = true;
                let msg = err.to_string();
                eprintln!("error importing {origin}: {msg}");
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
            Some(db.run_dedupe(cfg, false, false, 0, ctx.sink.as_ref())?)
        } else {
            None
        }
    } else {
        None
    };

    let output = ImportOutput {
        dry_run: args.dry_run,
        batches,
        dedupe,
    };

    if ctx.json {
        emit_json(&output)?;
    } else if !ctx.quiet {
        print_import_summary(&output, started.elapsed().as_secs_f64());
    }

    if had_failure {
        return Err(CliError::Runtime(
            "one or more files failed to import".to_string(),
        ));
    }
    Ok(())
}

fn print_import_summary(output: &ImportOutput, elapsed_secs: f64) {
    let total_read: u64 = output.batches.iter().map(|b| b.events_read).sum();
    let total_inserted: u64 = output.batches.iter().map(|b| b.events_inserted).sum();
    let total_skipped: u64 = output.batches.iter().map(|b| b.events_skipped).sum();
    let total_warnings: u64 = output.batches.iter().map(|b| b.warning_count).sum();
    let rate = if elapsed_secs > 0.0 {
        total_read as f64 / elapsed_secs
    } else {
        total_read as f64
    };

    let mode = if output.dry_run { " (dry-run)" } else { "" };
    println!(
        "Imported {} batch(es){mode}: read={total_read}, inserted={total_inserted}, skipped={total_skipped}, warnings={total_warnings} ({rate:.0} events/s)",
        output.batches.len()
    );
    if let Some(ref d) = output.dedupe {
        println!(
            "Dedupe complete: raw={}, canonical={}, merged={}",
            d.raw_events_scanned, d.canonical_listens, d.duplicates_merged
        );
    }
}
