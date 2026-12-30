use listenlog_core::exporters::{format_utc_iso, parse_date_bound};
use listenlog_store_sqlite::{ListenQueryFilter, SqliteStore};

use crate::cli::{
    CliSourceFilter, QueryArgs, QueryArtistsArgs, QueryCommand, QueryPlaysArgs, QueryTracksArgs,
};
use crate::commands::{CliError, RunContext, emit_json, fmt_count};

pub fn run_query(ctx: &RunContext, args: &QueryArgs) -> Result<(), CliError> {
    if !ctx.db_path.exists() {
        return Err(CliError::Runtime(format!(
            "database does not exist: {}",
            ctx.db_path.display()
        )));
    }
    let store = SqliteStore::open(&ctx.db_path)?;

    match &args.command {
        QueryCommand::Plays(a) => run_query_plays(ctx, &store, a),
        QueryCommand::Tracks(a) => run_query_tracks(ctx, &store, a),
        QueryCommand::Artists(a) => run_query_artists(ctx, &store, a),
        QueryCommand::Sources { listen_id } => run_query_sources(ctx, &store, *listen_id),
    }
}

fn run_query_plays(
    ctx: &RunContext,
    store: &SqliteStore,
    args: &QueryPlaysArgs,
) -> Result<(), CliError> {
    let filter = build_filter(
        args.artist.clone(),
        args.track.clone(),
        args.source,
        args.from.as_deref(),
        args.to.as_deref(),
        args.limit,
    )?;
    let listens = store.query_listens(&filter)?;

    if ctx.json {
        emit_json(&listens)?;
    } else if !ctx.quiet {
        if listens.is_empty() {
            println!("No matching plays found.");
        } else {
            for l in &listens {
                let ts = format_utc_iso(l.started_at_utc);
                if ctx.verbose {
                    println!(
                        "#{} {ts}  {} — {}  [source={}, count={}, ms={}]",
                        l.id,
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
                println!("({} play(s) shown)", fmt_count(listens.len() as u64));
            }
        }
    }
    Ok(())
}

fn run_query_tracks(
    ctx: &RunContext,
    store: &SqliteStore,
    args: &QueryTracksArgs,
) -> Result<(), CliError> {
    let filter = build_filter(
        args.artist.clone(),
        args.track.clone(),
        args.source,
        args.from.as_deref(),
        args.to.as_deref(),
        args.limit,
    )?;
    let tracks = store.query_tracks(&filter)?;

    if ctx.json {
        emit_json(&tracks)?;
    } else if !ctx.quiet {
        if tracks.is_empty() {
            println!("No matching tracks found.");
        } else {
            for (i, t) in tracks.iter().enumerate() {
                let time = format_total_ms(t.total_ms);
                println!(
                    "{:>3}. {} — {}  ({} plays, {time})",
                    i + 1,
                    t.artist,
                    t.track,
                    fmt_count(t.play_count)
                );
            }
        }
    }
    Ok(())
}

fn run_query_artists(
    ctx: &RunContext,
    store: &SqliteStore,
    args: &QueryArtistsArgs,
) -> Result<(), CliError> {
    let filter = build_filter(
        args.artist.clone(),
        None,
        args.source,
        args.from.as_deref(),
        args.to.as_deref(),
        args.limit,
    )?;
    let artists = store.query_artists(&filter)?;

    if ctx.json {
        emit_json(&artists)?;
    } else if !ctx.quiet {
        if artists.is_empty() {
            println!("No matching artists found.");
        } else {
            for (i, a) in artists.iter().enumerate() {
                let time = format_total_ms(a.total_ms);
                println!(
                    "{:>3}. {}  ({} plays, {} tracks, {time})",
                    i + 1,
                    a.artist,
                    fmt_count(a.play_count),
                    fmt_count(a.unique_tracks)
                );
            }
        }
    }
    Ok(())
}

fn run_query_sources(
    ctx: &RunContext,
    store: &SqliteStore,
    listen_id: i64,
) -> Result<(), CliError> {
    let Some(prov) = store.query_listen_provenance(listen_id)? else {
        return Err(CliError::Runtime(format!(
            "canonical listen #{listen_id} not found"
        )));
    };

    if ctx.json {
        emit_json(&prov)?;
    } else if !ctx.quiet {
        let l = &prov.listen;
        let ts = format_utc_iso(l.started_at_utc);
        let dur = l
            .ms_played
            .map(|ms| format!(" ({})", format_duration_ms(ms)))
            .unwrap_or_default();
        println!(
            "Listen #{} — {} — {}{dur} [{}]",
            l.id, l.artist, l.track, ts
        );
        println!("Sources ({}):", prov.sources.len());
        for s in &prov.sources {
            let s_ts = format_utc_iso(s.started_at_utc);
            let s_dur = s
                .ms_played
                .map(format_duration_ms)
                .unwrap_or_else(|| "—".to_string());
            println!(
                "  raw #{:<8} {:<18} {s_ts}  dur={:<6} reason={:<16} delta={}s",
                s.id, s.source, s_dur, s.match_reason, s.delta_secs
            );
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

fn build_filter(
    artist: Option<String>,
    track: Option<String>,
    source: Option<CliSourceFilter>,
    from: Option<&str>,
    to: Option<&str>,
    limit: usize,
) -> Result<ListenQueryFilter, CliError> {
    let from_utc = match from {
        Some(raw) => Some(
            parse_date_bound(raw, false)
                .map_err(|e| CliError::Validation(format!("--from: {e}")))?,
        ),
        None => None,
    };
    let to_utc = match to {
        Some(raw) => Some(
            parse_date_bound(raw, true).map_err(|e| CliError::Validation(format!("--to: {e}")))?,
        ),
        None => None,
    };
    Ok(ListenQueryFilter {
        artist,
        track,
        search: None,
        source: source.map(Into::into),
        from_utc,
        to_utc,
        limit,
        offset: 0,
    })
}

pub(crate) fn format_duration_ms(ms: i64) -> String {
    let total_secs = (ms.max(0) + 500) / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}

pub(crate) fn format_total_ms(ms: i64) -> String {
    let total_mins = ms.max(0) / 60_000;
    let hours = total_mins / 60;
    let mins = total_mins % 60;
    if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}
