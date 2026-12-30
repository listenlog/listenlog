use listenlog_core::ExportFormat;
use listenlog_core::dto::ExportConfig;
use listenlog_core::exporters::{format_utc_iso, parse_date_bound};
use listenlog_io::write_export_file;
use listenlog_store_sqlite::SqliteStore;

use crate::cli::{ExportArgs, StatsArgs};
use crate::commands::{CliError, RunContext, emit_json};

pub fn run_export(ctx: &RunContext, args: &ExportArgs) -> Result<(), CliError> {
    if !ctx.db_path.exists() {
        return Err(CliError::Runtime(format!(
            "database does not exist: {}",
            ctx.db_path.display()
        )));
    }

    let format: ExportFormat = args.format.into();
    let mut cfg = ExportConfig::for_format(format);
    if let Some(ref from) = args.from {
        cfg.from_utc = Some(
            parse_date_bound(from, false)
                .map_err(|e| CliError::Validation(format!("--from: {e}")))?,
        );
    }
    if let Some(ref to) = args.to {
        cfg.to_utc = Some(
            parse_date_bound(to, true).map_err(|e| CliError::Validation(format!("--to: {e}")))?,
        );
    }
    cfg.sources = args.sources.iter().copied().map(Into::into).collect();
    if let Some(min_ms) = args.min_ms {
        cfg.min_ms = min_ms;
    }
    if let Some(default_ms) = args.default_ms {
        cfg.default_ms = Some(default_ms);
    }
    cfg.exclude_skipped = args.exclude_skipped;

    let store = SqliteStore::open(&ctx.db_path)?;
    let listens = store.query_listens_for_export(&cfg)?;
    let report = write_export_file(&listens, &cfg, &args.output, args.force, &ctx.sink)?;
    ctx.sink.clear();
    tracing::info!(
        format = %report.format,
        listens = report.listens_exported,
        chunks = report.chunks_written,
        "export finished"
    );

    if ctx.json {
        emit_json(&report)?;
    } else if !ctx.quiet {
        println!(
            "Exported {} listen(s) ({} chunk(s)) as {} to {}",
            report.listens_exported, report.chunks_written, report.format, report.output_path
        );
    }
    Ok(())
}

pub fn run_stats(ctx: &RunContext, args: &StatsArgs) -> Result<(), CliError> {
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

    let store = SqliteStore::open(&ctx.db_path)?;
    let stats = store.query_stats(from_utc, to_utc, args.top)?;

    if ctx.json {
        emit_json(&stats)?;
    } else if !ctx.quiet {
        println!("Raw events:        {}", stats.raw_events);
        println!("Canonical listens: {}", stats.canonical_listens);
        println!("Dedupe ratio:      {:.1}%", stats.dedupe_ratio * 100.0);
        if let (Some(first), Some(last)) = (stats.earliest_utc, stats.latest_utc) {
            println!(
                "Date coverage:     {} .. {}",
                format_utc_iso(first),
                format_utc_iso(last)
            );
        }
        if !stats.sources.is_empty() {
            println!("\nSources:");
            for s in &stats.sources {
                println!(
                    "  {:<18} raw={:<8} primary={}",
                    s.source, s.raw_events, s.primary_listens
                );
            }
        }
        if !stats.top_artists.is_empty() {
            println!("\nTop Artists:");
            for (i, a) in stats.top_artists.iter().enumerate() {
                println!("  {:>2}. {:<32} {}", i + 1, a.label, a.play_count);
            }
        }
        if !stats.top_tracks.is_empty() {
            println!("\nTop Tracks:");
            for (i, t) in stats.top_tracks.iter().enumerate() {
                let artist = t.secondary.as_deref().unwrap_or("");
                println!(
                    "  {:>2}. {} - {} ({})",
                    i + 1,
                    artist,
                    t.label,
                    t.play_count
                );
            }
        }
    }

    Ok(())
}
