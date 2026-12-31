use std::time::Instant;

use listenlog_core::dto::DedupeReport;
use listenlog_core::exporters::parse_date_bound;
use listenlog_io::{
    DEFAULT_LASTFM_BASE_URL, DEFAULT_LISTENBRAINZ_BASE_URL, IoError, SyncCursor, SyncOptions,
    SyncService, run_sync as run_remote_sync,
};
use listenlog_store_sqlite::{SqliteStore, SyncStateRow};
use serde::Serialize;

use crate::cli::{CliSyncProvider, SyncArgs};
use crate::commands::{CliError, RunContext, emit_json, fmt_count};

#[derive(Debug, Serialize)]
struct SyncOutput {
    source: String,
    account: String,
    pages_fetched: u64,
    events_fetched: u64,
    events_inserted: u64,
    events_skipped: u64,
    warning_count: u64,
    backfill_complete: bool,
    dedupe: Option<DedupeReport>,
}

pub fn run_sync(ctx: &RunContext, args: &SyncArgs) -> Result<(), CliError> {
    let started = Instant::now();
    let service = build_service(args)?;
    let from_utc = match args.from {
        Some(ref raw) => Some(
            parse_date_bound(raw, false)
                .map_err(|e| CliError::Validation(format!("--from: {e}")))?,
        ),
        None => None,
    };

    let store = SqliteStore::open(&ctx.db_path)?;
    let source = service.source_kind();
    let account = service.account_key();

    let initial_cursor = store
        .read_sync_state(source, &account)?
        .map(|row| SyncCursor {
            forward_cursor_ts_utc: row.forward_cursor_ts_utc,
            backfill_to_ts_utc: row.backfill_to_ts_utc,
            backfill_complete: row.backfill_complete,
        })
        .unwrap_or_default();

    let default_interval_ms = match args.provider {
        CliSyncProvider::Lastfm => 400,
        CliSyncProvider::Listenbrainz | CliSyncProvider::Koito => 0,
    };
    let options = SyncOptions {
        from_utc,
        full: args.full,
        min_request_interval_ms: args.request_interval_ms.unwrap_or(default_interval_ms),
        ..SyncOptions::default()
    };

    tracing::info!(
        source = %source,
        account = %account,
        full = args.full,
        "starting remote sync"
    );

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| CliError::Runtime(format!("failed starting async runtime: {err}")))?;

    let mut store = store;
    let batch_id = store.begin_sync_batch(source, &account)?;
    let store_cell = std::cell::RefCell::new(store);
    let sync_res = rt.block_on(run_remote_sync(
        &service,
        initial_cursor,
        options,
        &ctx.interrupted,
        &ctx.sink,
        |events, skipped, warnings, cursor| {
            let state = SyncStateRow {
                forward_cursor_ts_utc: cursor.forward_cursor_ts_utc,
                backfill_to_ts_utc: cursor.backfill_to_ts_utc,
                backfill_complete: cursor.backfill_complete,
            };
            let res = store_cell
                .borrow_mut()
                .commit_sync_page_into_batch(
                    Some(batch_id),
                    source,
                    &account,
                    &events,
                    skipped,
                    &warnings,
                    &state,
                )
                .map_err(|err| IoError::Api(format!("SQLite checkpoint failed: {err}")));
            async move { res }
        },
    ));
    let mut store = store_cell.into_inner();
    let _ = store.finish_sync_batch(batch_id, sync_res.is_ok());
    let report = sync_res?;

    let dedupe = if !args.no_dedupe {
        let cfg = store.read_dedupe_config()?;
        Some(store.run_dedupe(cfg, false, false, 0, &ctx.sink)?)
    } else {
        None
    };

    ctx.sink.clear();

    let elapsed = started.elapsed().as_secs_f64();
    tracing::info!(
        source = %source,
        account = %account,
        pages = report.pages_fetched,
        fetched = report.events_fetched,
        inserted = report.events_inserted,
        elapsed_ms = (elapsed * 1000.0) as u64,
        "sync finished"
    );

    let out = SyncOutput {
        source: source.as_str().to_string(),
        account: report.account,
        pages_fetched: report.pages_fetched,
        events_fetched: report.events_fetched,
        events_inserted: report.events_inserted,
        events_skipped: report.events_skipped,
        warning_count: report.warning_count,
        backfill_complete: report.cursor.backfill_complete,
        dedupe,
    };

    if ctx.json {
        emit_json(&out)?;
    } else if !ctx.quiet {
        if ctx.verbose {
            println!(
                "Synced {} ({}) in {elapsed:.1}s: pages={}, fetched={}, inserted={}, skipped={}, warnings={}",
                out.source,
                out.account,
                out.pages_fetched,
                fmt_count(out.events_fetched),
                fmt_count(out.events_inserted),
                fmt_count(out.events_skipped),
                fmt_count(out.warning_count)
            );
            if let Some(ref d) = out.dedupe {
                println!(
                    "Dedupe complete: raw={}, canonical={}, merged={}",
                    fmt_count(d.raw_events_scanned),
                    fmt_count(d.canonical_listens),
                    fmt_count(d.duplicates_merged)
                );
            }
        } else {
            if out.events_inserted == 0 {
                println!(
                    "Already up to date for {} ({}) in {elapsed:.1}s",
                    out.source, out.account
                );
            } else {
                println!(
                    "Synced {} new plays from {} ({}) in {elapsed:.1}s",
                    fmt_count(out.events_inserted),
                    out.source,
                    out.account
                );
            }
            if let Some(ref d) = out.dedupe {
                println!(
                    "Library ready: {} unique listens ({} duplicates merged)",
                    fmt_count(d.canonical_listens),
                    fmt_count(d.duplicates_merged)
                );
            }
        }
    }

    Ok(())
}

fn build_service(args: &SyncArgs) -> Result<SyncService, CliError> {
    match args.provider {
        CliSyncProvider::Lastfm => {
            let api_key = args
                .api_key
                .clone()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    CliError::Validation(
                        "Last.fm sync requires --api-key or LASTFM_API_KEY".to_string(),
                    )
                })?;
            let api_secret = args.api_secret.clone().filter(|s| !s.trim().is_empty());
            let session_key = args.session_key.clone().filter(|s| !s.trim().is_empty());
            if session_key.is_some() && api_secret.is_none() {
                return Err(CliError::Validation(
                    "LASTFM_SESSION_KEY / --session-key also requires LASTFM_API_SECRET / --api-secret for request signing".to_string(),
                ));
            }
            let base_url = args
                .base_url
                .clone()
                .unwrap_or_else(|| DEFAULT_LASTFM_BASE_URL.to_string());
            Ok(SyncService::Lastfm {
                user: args.user.clone(),
                api_key,
                api_secret,
                session_key,
                base_url,
            })
        }
        CliSyncProvider::Listenbrainz => {
            let token = args
                .token
                .clone()
                .or_else(|| std::env::var("LISTENBRAINZ_TOKEN").ok())
                .filter(|s| !s.trim().is_empty());
            let base_url = args
                .base_url
                .clone()
                .unwrap_or_else(|| DEFAULT_LISTENBRAINZ_BASE_URL.to_string());
            Ok(SyncService::Listenbrainz {
                user: args.user.clone(),
                token,
                base_url,
            })
        }
        CliSyncProvider::Koito => {
            let base_url = args
                .base_url
                .clone()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    CliError::Validation(
                        "Koito sync requires --base-url (e.g. https://koito.example.com)"
                            .to_string(),
                    )
                })?;
            let token = args
                .token
                .clone()
                .or_else(|| std::env::var("KOITO_TOKEN").ok())
                .filter(|s| !s.trim().is_empty());
            Ok(SyncService::Koito {
                user: args.user.clone(),
                token,
                base_url,
            })
        }
    }
}
