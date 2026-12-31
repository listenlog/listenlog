use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use listenlog_core::dto::{
    JobAccepted, JobKind, ProgressEvent, SyncCredentialsUpdate, SyncStatusEntry, SyncTriggerRequest,
};
use listenlog_core::{ProgressSink, SourceKind};
use listenlog_io::{
    ConnectionCredentials, DEFAULT_LASTFM_BASE_URL, DEFAULT_LISTENBRAINZ_BASE_URL, IoError,
    SyncCursor, SyncOptions, SyncService, run_sync,
};
use listenlog_store_sqlite::SyncStateRow;

use crate::AppState;
use crate::error::ServerError;
use crate::jobs::JobProgressSink;

/// `GET /api/v1/sync/status` — returns per-connection cursor & configured status (never raw secrets).
pub async fn get_sync_status(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<SyncStatusEntry>>, ServerError> {
    let creds = state.credentials.load_effective()?;
    let rows = state
        .read_pool
        .run(|store| store.list_sync_states())
        .await?;

    let entries = creds
        .effective_connections()
        .into_iter()
        .map(|conn| {
            let key = conn.sync_account_key();
            let latest = rows.iter().find(|r| {
                r.source == conn.source
                    && (key.as_deref() == Some(r.account.as_str())
                        || conn.account.as_deref() == Some(r.account.as_str()))
            });
            SyncStatusEntry {
                id: conn.id.clone(),
                source: conn.source,
                label: conn.label.clone(),
                account: conn.account.clone(),
                base_url: conn.base_url.clone(),
                configured: conn.is_configured(),
                forward_cursor_ts_utc: latest.and_then(|r| r.state.forward_cursor_ts_utc),
                backfill_complete: latest.is_some_and(|r| r.state.backfill_complete),
                updated_at_utc: latest.map(|r| r.updated_at_utc),
            }
        })
        .collect();

    Ok(Json(entries))
}

/// `PUT /api/v1/sync/credentials` — write-only upsert to sibling `0600` `credentials.toml`.
pub async fn put_sync_credentials(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<SyncCredentialsUpdate>,
) -> Result<StatusCode, ServerError> {
    state
        .credentials
        .upsert_connection(&payload)
        .map_err(|err| ServerError::BadRequest(err.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/sync/connections/:id` — removes a saved connection from `credentials.toml`.
pub async fn delete_sync_connection(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<StatusCode, ServerError> {
    let removed = state
        .credentials
        .delete_connection(&id)
        .map_err(|err| ServerError::Internal(err.to_string()))?;
    if !removed {
        return Err(ServerError::NotFound(format!(
            "connection '{id}' not found"
        )));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/v1/sync/:source` — triggers async remote sync job (`202 Accepted`).
pub async fn post_sync_source(
    State(state): State<Arc<AppState>>,
    Path(source_str): Path<String>,
    body: Option<Json<SyncTriggerRequest>>,
) -> Result<(StatusCode, Json<JobAccepted>), ServerError> {
    let source = SourceKind::from_str(&source_str)?;
    if !matches!(
        source,
        SourceKind::Lastfm | SourceKind::Listenbrainz | SourceKind::Koito
    ) {
        return Err(ServerError::BadRequest(format!(
            "source '{source}' is not syncable"
        )));
    }
    let req = body.map(|b| b.0).unwrap_or_default();
    let creds = state.credentials.load_effective()?;
    let conn = if let Some(ref cid) = req.connection_id {
        let found = creds.find_connection(cid).ok_or_else(|| {
            ServerError::NotFound(format!("connection '{cid}' is not configured"))
        })?;
        if found.source != source {
            return Err(ServerError::BadRequest(format!(
                "connection '{cid}' belongs to '{}', not '{source}'",
                found.source
            )));
        }
        found
    } else {
        creds.find_by_source(source).ok_or_else(|| {
            ServerError::BadRequest(format!("no '{source}' connection is configured"))
        })?
    };

    let account_override = req.account.as_deref().filter(|s| !s.trim().is_empty());
    let service = build_sync_service(&conn, account_override)?;
    let sync_lock_key = format!("{}:{}", service.source_kind(), service.account_key());

    if !state.jobs.try_acquire_sync(&sync_lock_key) {
        return Err(ServerError::Conflict(format!(
            "sync for '{sync_lock_key}' is already running"
        )));
    }

    let (job_id, cancel_flag) = state.jobs.create_with_cancel(JobKind::Sync);
    let job_id_ret = job_id.clone();
    let state_bg = Arc::clone(&state);
    let full = req.full.unwrap_or(false);
    let no_dedupe = req.no_dedupe.unwrap_or(false);

    tokio::spawn(async move {
        let sink = Arc::new(JobProgressSink::new(
            Arc::clone(&state_bg.jobs),
            job_id.clone(),
        ));
        let res = execute_sync_job(
            Arc::clone(&state_bg),
            service,
            full,
            no_dedupe,
            cancel_flag,
            Arc::clone(&sink),
        )
        .await;
        match res {
            Ok(summary) => sink.emit(ProgressEvent::JobCompleted { summary }),
            Err(err) => sink.emit(ProgressEvent::JobFailed { error: err }),
        }
        state_bg.jobs.release_sync(&sync_lock_key);
    });

    Ok((
        StatusCode::ACCEPTED,
        Json(JobAccepted { job_id: job_id_ret }),
    ))
}

fn build_sync_service(
    conn: &ConnectionCredentials,
    account_override: Option<&str>,
) -> Result<SyncService, ServerError> {
    match conn.source {
        SourceKind::Lastfm => {
            let api_key = conn.api_key.clone().ok_or_else(|| {
                ServerError::BadRequest("Last.fm api_key is not configured".to_string())
            })?;
            let user = account_override
                .map(String::from)
                .or_else(|| conn.account.clone())
                .ok_or_else(|| {
                    ServerError::BadRequest(
                        "Last.fm account username is not configured".to_string(),
                    )
                })?;
            Ok(SyncService::Lastfm {
                user,
                api_key,
                api_secret: conn.api_secret.clone(),
                session_key: conn.session_key.clone(),
                base_url: DEFAULT_LASTFM_BASE_URL.to_string(),
            })
        }
        SourceKind::Listenbrainz => {
            let user = account_override
                .map(String::from)
                .or_else(|| conn.account.clone())
                .ok_or_else(|| {
                    ServerError::BadRequest(
                        "ListenBrainz account username is not configured".to_string(),
                    )
                })?;
            Ok(SyncService::Listenbrainz {
                user,
                token: conn.token.clone(),
                base_url: DEFAULT_LISTENBRAINZ_BASE_URL.to_string(),
            })
        }
        SourceKind::Koito => {
            let base_url = conn.base_url.clone().ok_or_else(|| {
                ServerError::BadRequest("Koito base_url is not configured".to_string())
            })?;
            let user = account_override
                .map(String::from)
                .or_else(|| conn.account.clone())
                .ok_or_else(|| {
                    ServerError::BadRequest("Koito account username is not configured".to_string())
                })?;
            Ok(SyncService::Koito {
                user,
                token: conn.token.clone(),
                base_url,
            })
        }
        other => Err(ServerError::BadRequest(format!(
            "source '{other}' is not syncable"
        ))),
    }
}

async fn execute_sync_job(
    state: Arc<AppState>,
    service: SyncService,
    full: bool,
    no_dedupe: bool,
    cancel_flag: Arc<AtomicBool>,
    sink: Arc<JobProgressSink>,
) -> Result<String, String> {
    let source = service.source_kind();
    let account = service.account_key();
    let acct_for_read = account.clone();
    let initial_cursor = state
        .read_pool
        .run(move |store| store.read_sync_state(source, &acct_for_read))
        .await
        .map_err(|err| format!("{err:?}"))?
        .map(|row| SyncCursor {
            forward_cursor_ts_utc: row.forward_cursor_ts_utc,
            backfill_to_ts_utc: row.backfill_to_ts_utc,
            backfill_complete: row.backfill_complete,
        })
        .unwrap_or_default();

    let options = SyncOptions {
        full,
        min_request_interval_ms: if source == SourceKind::Lastfm { 400 } else { 0 },
        ..SyncOptions::default()
    };

    let acct_for_batch = account.clone();
    let batch_id = state
        .writer
        .run(move |store| store.begin_sync_batch(source, &acct_for_batch))
        .await
        .map_err(|err| format!("{err:?}"))?;

    let sync_res = run_sync(
        &service,
        initial_cursor,
        options,
        cancel_flag.as_ref(),
        sink.as_ref(),
        |events, skipped, warnings, cursor| {
            let writer = state.writer.clone();
            let acct = account.clone();
            async move {
                let row = SyncStateRow {
                    forward_cursor_ts_utc: cursor.forward_cursor_ts_utc,
                    backfill_to_ts_utc: cursor.backfill_to_ts_utc,
                    backfill_complete: cursor.backfill_complete,
                };
                writer
                    .run(move |store| {
                        store.commit_sync_page_into_batch(
                            Some(batch_id),
                            source,
                            &acct,
                            &events,
                            skipped,
                            &warnings,
                            &row,
                        )
                    })
                    .await
                    .map_err(|err| IoError::Api(format!("{err:?}")))
            }
        },
    )
    .await;

    let cancelled = matches!(sync_res, Err(IoError::Interrupted));
    let succeeded = sync_res.is_ok();
    let _ = state
        .writer
        .run(move |store| store.finish_sync_batch(batch_id, succeeded || cancelled))
        .await;

    if cancelled {
        return Err("Cancelled by user (progress saved)".to_string());
    }
    let report = sync_res.map_err(|err| err.to_string())?;

    if !no_dedupe && report.events_inserted > 0 {
        let sink_d = Arc::clone(&sink);
        state
            .writer
            .run(move |store| {
                let cfg = store.read_dedupe_config()?;
                store.run_dedupe(cfg, false, false, 0, sink_d.as_ref())
            })
            .await
            .map_err(|err| format!("dedupe failed: {err:?}"))?;
    }

    Ok(format!(
        "Synced {} new events from {source} ({account})",
        report.events_inserted
    ))
}
