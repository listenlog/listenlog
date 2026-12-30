mod lastfm;
mod lastfm_auth;
mod listenbrainz;
mod types;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use listenlog_core::dto::ParseWarning;
use listenlog_core::{ProgressEvent, ProgressSink, RawEvent, SourceKind};
use reqwest::blocking::Client;

use crate::error::IoError;

pub use lastfm::DEFAULT_LASTFM_BASE_URL;
pub use lastfm_auth::{
    LastfmSession, compute_lastfm_api_sig, exchange_lastfm_session, lastfm_authorize_url,
    request_lastfm_auth_token,
};
pub use listenbrainz::DEFAULT_LISTENBRAINZ_BASE_URL;
pub use types::{SyncCursor, SyncOptions, SyncRunReport, SyncService};

pub(crate) struct FetchedPage {
    pub events: Vec<RawEvent>,
    pub skipped: u64,
    pub warnings: Vec<ParseWarning>,
}

/// Executes the two-phase timestamp-bounded sync protocol (ADR-0005).
///
/// Calls `on_page` after every fetched page so callers can commit `raw_events` and the updated
/// `SyncCursor` atomically in a single `BEGIN IMMEDIATE` SQLite transaction.
pub fn run_sync<F>(
    service: &SyncService,
    initial_cursor: SyncCursor,
    options: SyncOptions,
    interrupted: &AtomicBool,
    progress: &dyn ProgressSink,
    mut on_page: F,
) -> Result<SyncRunReport, IoError>
where
    F: FnMut(&[RawEvent], u64, &[ParseWarning], &SyncCursor) -> Result<u64, IoError>,
{
    let client = Client::builder()
        .user_agent(format!("listenlog/{}", listenlog_core::VERSION))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|err| IoError::Http(format!("failed to build HTTP client: {err}")))?;

    let mut cursor = initial_cursor;
    if options.full {
        cursor.backfill_to_ts_utc = None;
        cursor.backfill_complete = false;
    }

    let source = service.source_kind();
    let account = service.account_key();
    let stage = format!("sync:{source}:{account}");

    progress.emit(ProgressEvent::StageStarted {
        stage: stage.clone(),
        total: None,
    });

    let mut pages_fetched = 0u64;
    let mut events_fetched = 0u64;
    let mut events_inserted = 0u64;
    let mut events_skipped = 0u64;
    let mut warning_count = 0u64;

    // Phase 1: Reverse-chronological backfill until empty or lower bound reached.
    while !cursor.backfill_complete {
        if interrupted.load(Ordering::SeqCst) {
            return Err(IoError::Interrupted);
        }

        let prev_to = cursor.backfill_to_ts_utc;
        let page = fetch_page(
            &client,
            service,
            options.from_utc,
            prev_to,
            options,
            interrupted,
        )?;
        pages_fetched += 1;

        let min_ts = page.events.iter().map(|e| e.started_at_utc).min();
        let max_ts = page.events.iter().map(|e| e.started_at_utc).max();

        if let Some(mx) = max_ts {
            cursor.forward_cursor_ts_utc =
                Some(cursor.forward_cursor_ts_utc.map_or(mx, |cur| cur.max(mx)));
        }

        match min_ts {
            None => cursor.backfill_complete = true,
            Some(mn) => {
                let hit_lower = options.from_utc.is_some_and(|from| mn <= from);
                let stuck = prev_to.is_some_and(|prev| mn >= prev);
                if hit_lower || stuck {
                    cursor.backfill_complete = true;
                } else {
                    cursor.backfill_to_ts_utc = Some(mn);
                }
            }
        }

        let inserted = on_page(&page.events, page.skipped, &page.warnings, &cursor)?;
        events_fetched += page.events.len() as u64;
        events_inserted += inserted;
        events_skipped += page.skipped;
        warning_count += page.warnings.len() as u64;

        progress.emit(ProgressEvent::Progress {
            stage: stage.clone(),
            current: events_fetched,
            total: None,
            message: Some(format!(
                "Synced {events_fetched} plays ({pages_fetched} page(s))"
            )),
        });
    }

    // Phase 2: Incremental forward sync from `forward_cursor_ts_utc`.
    if pages_fetched == 0
        && let Some(forward_from) = cursor.forward_cursor_ts_utc.or(options.from_utc)
    {
        let mut upper_bound: Option<i64> = None;
        loop {
            if interrupted.load(Ordering::SeqCst) {
                return Err(IoError::Interrupted);
            }

            let page = fetch_page(
                &client,
                service,
                Some(forward_from),
                upper_bound,
                options,
                interrupted,
            )?;
            pages_fetched += 1;

            let min_ts = page.events.iter().map(|e| e.started_at_utc).min();
            let max_ts = page.events.iter().map(|e| e.started_at_utc).max();

            if let Some(mx) = max_ts {
                cursor.forward_cursor_ts_utc =
                    Some(cursor.forward_cursor_ts_utc.map_or(mx, |cur| cur.max(mx)));
            }

            let inserted = on_page(&page.events, page.skipped, &page.warnings, &cursor)?;
            events_fetched += page.events.len() as u64;
            events_inserted += inserted;
            events_skipped += page.skipped;
            warning_count += page.warnings.len() as u64;

            progress.emit(ProgressEvent::Progress {
                stage: stage.clone(),
                current: events_fetched,
                total: None,
                message: Some(format!(
                    "Synced {events_fetched} plays ({pages_fetched} page(s))"
                )),
            });

            match min_ts {
                None => break,
                Some(mn) if mn <= forward_from || upper_bound.is_some_and(|u| mn >= u) => break,
                Some(mn) => upper_bound = Some(mn),
            }
        }
    }

    progress.emit(ProgressEvent::StageFinished {
        stage,
        processed: events_fetched,
    });

    Ok(SyncRunReport {
        source,
        account,
        pages_fetched,
        events_fetched,
        events_inserted,
        events_skipped,
        warning_count,
        cursor,
    })
}

fn fetch_page(
    client: &Client,
    service: &SyncService,
    min_ts: Option<i64>,
    max_ts: Option<i64>,
    options: SyncOptions,
    interrupted: &AtomicBool,
) -> Result<FetchedPage, IoError> {
    match service {
        SyncService::Lastfm {
            user,
            api_key,
            api_secret,
            session_key,
            base_url,
        } => lastfm::fetch_lastfm_page(
            client,
            base_url,
            user,
            api_key,
            api_secret.as_deref(),
            session_key.as_deref(),
            min_ts,
            max_ts,
            options,
            interrupted,
        ),
        SyncService::Listenbrainz {
            user,
            token,
            base_url,
        } => listenbrainz::fetch_lb_page(
            client,
            SourceKind::Listenbrainz,
            base_url,
            user,
            token.as_deref(),
            min_ts,
            max_ts,
            options,
            interrupted,
        ),
        SyncService::Koito {
            user,
            token,
            base_url,
        } => listenbrainz::fetch_lb_page(
            client,
            SourceKind::Koito,
            base_url,
            user,
            token.as_deref(),
            min_ts,
            max_ts,
            options,
            interrupted,
        ),
    }
}

pub(crate) fn sleep_interruptible(
    duration: Duration,
    interrupted: &AtomicBool,
) -> Result<(), IoError> {
    let step = Duration::from_millis(50);
    let mut remaining = duration;
    while !remaining.is_zero() {
        if interrupted.load(Ordering::SeqCst) {
            return Err(IoError::Interrupted);
        }
        let chunk = remaining.min(step);
        std::thread::sleep(chunk);
        remaining = remaining.saturating_sub(chunk);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
