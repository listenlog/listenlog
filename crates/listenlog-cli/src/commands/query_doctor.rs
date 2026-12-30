use listenlog_core::exporters::{format_utc_iso, parse_date_bound};
use listenlog_store_sqlite::{ListenQueryFilter, SqliteStore};

use crate::cli::QueryArgs;
use crate::commands::{CliError, RunContext, emit_json, fmt_count};

pub fn run_query(ctx: &RunContext, args: &QueryArgs) -> Result<(), CliError> {
    if !ctx.db_path.exists() {
        return Err(CliError::Runtime(format!(
            "database does not exist: {}",
            ctx.db_path.display()
        )));
    }

    let from_utc = match args.from {
        Some(ref raw) => Some(
            parse_date_bound(raw, false)
                .map_err(|e| CliError::Validation(format!("--from: {e}")))?,
        ),
        None => None,
    };
    let to_utc = match args.to {
        Some(ref raw) => Some(
            parse_date_bound(raw, true).map_err(|e| CliError::Validation(format!("--to: {e}")))?,
        ),
        None => None,
    };

    let filter = ListenQueryFilter {
        artist: args.artist.clone(),
        track: args.track.clone(),
        source: args.source.map(Into::into),
        from_utc,
        to_utc,
        limit: args.limit,
    };

    let store = SqliteStore::open(&ctx.db_path)?;
    let listens = store.query_listens(&filter)?;

    if ctx.json {
        emit_json(&listens)?;
    } else if !ctx.quiet {
        if listens.is_empty() {
            println!("No matching listens found.");
        } else {
            for l in &listens {
                let ts = format_utc_iso(l.started_at_utc);
                if ctx.verbose {
                    println!(
                        "{ts}  {} — {}  [source={}, count={}, ms={}]",
                        l.artist,
                        l.track,
                        l.primary_source,
                        l.source_count,
                        l.ms_played
                            .map(|m| m.to_string())
                            .unwrap_or_else(|| "null".to_string())
                    );
                } else {
                    let dur = l
                        .ms_played
                        .map(|ms| format!(" ({})", format_duration_ms(ms)))
                        .unwrap_or_default();
                    println!(
                        "{}  {} — {}{dur}",
                        ts[..16].replace('T', " "),
                        l.artist,
                        l.track
                    );
                }
            }
            if ctx.verbose {
                println!("({} listen(s) shown)", fmt_count(listens.len() as u64));
            }
        }
    }

    Ok(())
}

pub fn run_doctor(ctx: &RunContext) -> Result<(), CliError> {
    if !ctx.db_path.exists() {
        return Err(CliError::Runtime(format!(
            "database does not exist: {}",
            ctx.db_path.display()
        )));
    }

    let store = SqliteStore::open(&ctx.db_path)?;
    let report = store.run_doctor(Some(&ctx.db_path))?;

    tracing::info!(
        ok = report.ok,
        schema_version = report.schema_version,
        wal_bytes = report.wal_bytes,
        orphaned_raw_events = report.orphaned_raw_events,
        stale_running_batches = report.stale_running_batches,
        "doctor check finished"
    );

    if ctx.json {
        emit_json(&report)?;
    } else if !ctx.quiet {
        let status = if report.ok { "OK" } else { "FAILED" };
        println!("Database health:       {status}");
        println!("Schema version:        v{}", report.schema_version);
        println!(
            "WAL size:              {} bytes",
            fmt_count(report.wal_bytes)
        );
        println!(
            "Orphaned raw events:   {}",
            fmt_count(report.orphaned_raw_events)
        );
        println!(
            "Stale running batches: {}",
            fmt_count(report.stale_running_batches)
        );
        if !report.ok {
            for msg in &report.integrity_messages {
                eprintln!("integrity_check: {msg}");
            }
        }
    }

    if !report.ok {
        return Err(CliError::IntegrityFailure);
    }
    Ok(())
}

fn format_duration_ms(ms: i64) -> String {
    let total_secs = (ms.max(0) + 500) / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}
