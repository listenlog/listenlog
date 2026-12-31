mod lastfm;
mod lastfm_auth;
mod listenbrainz;
mod types;

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};

use listenlog_core::dto::ParseWarning;
use listenlog_core::{ProgressEvent, ProgressSink, RawEvent, SourceKind};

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
    pub total_events: Option<u64>,
    pub total_pages: Option<u32>,
}

/// Executes the two-phase timestamp-bounded sync protocol (ADR-0005) asynchronously.
///
/// Calls `on_page` after every fetched page so callers can commit `raw_events` and the updated
/// `SyncCursor` atomically in a single `BEGIN IMMEDIATE` SQLite transaction (or via the server
/// writer actor channel).
pub async fn run_sync<F, Fut>(
    service: &SyncService,
    initial_cursor: SyncCursor,
    options: SyncOptions,
    interrupted: &AtomicBool,
    progress: &dyn ProgressSink,
    mut on_page: F,
) -> Result<SyncRunReport, IoError>
where
    F: FnMut(Vec<RawEvent>, u64, Vec<ParseWarning>, SyncCursor) -> Fut,
    Fut: Future<Output = Result<u64, IoError>>,
{
    let mut cursor = initial_cursor;
    if options.full {
        cursor.backfill_to_ts_utc = None;
        cursor.backfill_complete = false;
    }

    let client = SyncClient::new(service, options)?;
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
    let mut estimated_total: Option<u64> = None;
    let mut estimated_pages: Option<u32> = None;

    while !cursor.backfill_complete {
        if interrupted.load(Ordering::SeqCst) {
            return Err(IoError::Interrupted);
        }

        let prev_to = cursor.backfill_to_ts_utc;
        let page = client
            .fetch_page(options.from_utc, prev_to, interrupted)
            .await?;
        pages_fetched += 1;
        if estimated_total.is_none() && page.total_events.is_some() {
            estimated_total = page.total_events;
            estimated_pages = page.total_pages;
        }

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

        let fetched_len = page.events.len() as u64;
        let skipped = page.skipped;
        let warn_len = page.warnings.len() as u64;
        let inserted = on_page(page.events, skipped, page.warnings, cursor.clone()).await?;
        events_fetched += fetched_len;
        events_inserted += inserted;
        events_skipped += skipped;
        warning_count += warn_len;

        let progress_current = compute_sync_current(
            events_fetched,
            estimated_total,
            page.total_events,
            fetched_len,
            cursor.backfill_complete,
        );
        progress.emit(ProgressEvent::Progress {
            stage: stage.clone(),
            current: progress_current,
            total: estimated_total,
            message: Some(format_sync_progress(
                progress_current,
                estimated_total,
                pages_fetched,
                estimated_pages,
            )),
        });
    }

    if pages_fetched == 0
        && let Some(forward_from) = cursor.forward_cursor_ts_utc.or(options.from_utc)
    {
        let mut upper_bound: Option<i64> = None;
        loop {
            if interrupted.load(Ordering::SeqCst) {
                return Err(IoError::Interrupted);
            }
            let page = client
                .fetch_page(Some(forward_from), upper_bound, interrupted)
                .await?;
            pages_fetched += 1;
            if estimated_total.is_none() && page.total_events.is_some() {
                estimated_total = page.total_events;
                estimated_pages = page.total_pages;
            }

            let min_ts = page.events.iter().map(|e| e.started_at_utc).min();
            let max_ts = page.events.iter().map(|e| e.started_at_utc).max();
            if let Some(mx) = max_ts {
                cursor.forward_cursor_ts_utc =
                    Some(cursor.forward_cursor_ts_utc.map_or(mx, |cur| cur.max(mx)));
            }

            let fetched_len = page.events.len() as u64;
            let skipped = page.skipped;
            let warn_len = page.warnings.len() as u64;
            let inserted = on_page(page.events, skipped, page.warnings, cursor.clone()).await?;
            events_fetched += fetched_len;
            events_inserted += inserted;
            events_skipped += skipped;
            warning_count += warn_len;

            let reached_end = match min_ts {
                None => true,
                Some(mn) => mn <= forward_from || upper_bound.is_some_and(|u| mn >= u),
            };
            let progress_current = compute_sync_current(
                events_fetched,
                estimated_total,
                page.total_events,
                fetched_len,
                reached_end,
            );
            progress.emit(ProgressEvent::Progress {
                stage: stage.clone(),
                current: progress_current,
                total: estimated_total,
                message: Some(format_sync_progress(
                    progress_current,
                    estimated_total,
                    pages_fetched,
                    estimated_pages,
                )),
            });

            if reached_end {
                break;
            }
            if let Some(mn) = min_ts {
                upper_bound = Some(mn);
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

enum SyncClient<'a> {
    Lastfm {
        client: lastfm_api::Client,
        user: &'a str,
        missing_session: bool,
    },
    Listenbrainz {
        client: listenbrainz_api::Client,
        source: SourceKind,
        user: &'a str,
    },
}

impl<'a> SyncClient<'a> {
    fn new(service: &'a SyncService, options: SyncOptions) -> Result<Self, IoError> {
        match service {
            SyncService::Lastfm {
                user,
                api_key,
                api_secret,
                session_key,
                base_url,
            } => Ok(Self::Lastfm {
                client: lastfm::build_lastfm_client(
                    base_url,
                    api_key,
                    api_secret.as_deref(),
                    session_key.as_deref(),
                    options,
                )?,
                user,
                missing_session: session_key.is_none(),
            }),
            SyncService::Listenbrainz {
                user,
                token,
                base_url,
            } => Ok(Self::Listenbrainz {
                client: listenbrainz::build_lb_client(base_url, token.as_deref(), options)?,
                source: SourceKind::Listenbrainz,
                user,
            }),
            SyncService::Koito {
                user,
                token,
                base_url,
            } => Ok(Self::Listenbrainz {
                client: listenbrainz::build_lb_client(base_url, token.as_deref(), options)?,
                source: SourceKind::Koito,
                user,
            }),
        }
    }

    async fn fetch_page(
        &self,
        min_ts: Option<i64>,
        max_ts: Option<i64>,
        _interrupted: &AtomicBool,
    ) -> Result<FetchedPage, IoError> {
        match self {
            Self::Lastfm {
                client,
                user,
                missing_session,
            } => lastfm::fetch_lastfm_page(client, user, *missing_session, min_ts, max_ts).await,
            Self::Listenbrainz {
                client,
                source,
                user,
            } => listenbrainz::fetch_lb_page(client, *source, user, min_ts, max_ts).await,
        }
    }
}

/// Computes drift-free progress when the API reports remaining window totals per page
/// (e.g. Last.fm `@attr.total`), avoiding 1-second boundary overlap double-counting.
fn compute_sync_current(
    events_fetched: u64,
    estimated_total: Option<u64>,
    page_remaining: Option<u64>,
    fetched_len: u64,
    is_final_page: bool,
) -> u64 {
    let Some(total) = estimated_total else {
        return events_fetched;
    };
    if is_final_page {
        return total;
    }
    let raw = match page_remaining {
        Some(rem) => total.saturating_sub(rem.saturating_sub(fetched_len)),
        None => events_fetched,
    };
    raw.min(total.saturating_sub(1))
}

fn format_sync_progress(
    current: u64,
    estimated_total: Option<u64>,
    pages_fetched: u64,
    estimated_pages: Option<u32>,
) -> String {
    match (estimated_total, estimated_pages) {
        (Some(tot), Some(tp)) => {
            let shown_page = pages_fetched.min(u64::from(tp));
            format!("Synced {current} / {tot} plays (page {shown_page} / {tp})")
        }
        (Some(tot), None) => {
            format!("Synced {current} / {tot} plays (page {pages_fetched})")
        }
        _ => format!("Synced {current} plays ({pages_fetched} page(s))"),
    }
}

#[cfg(test)]
mod tests;
