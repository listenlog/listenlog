use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use listenlog_core::dto::{NowPlayingState, ServerEvent};
use listenlog_core::{
    HashInput, NoopProgressSink, RawEvent, SourceKind, compute_source_event_hash, normalize_key,
};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::Notify;

use crate::AppState;
use crate::auth::ct_eq;

const MAX_SUBMIT_LISTENS: usize = 1_000;
const NOW_PLAYING_TTL_SECS: i64 = 300;
const MAX_WAIT_CEILING_SECS: u64 = 15;

/// Coordinates debounced single full-rebuild `run_dedupe` after live scrobbles.
pub struct DebouncedDeduper {
    dirty: AtomicBool,
    pending_count: AtomicU64,
    notify: Notify,
}

impl Default for DebouncedDeduper {
    fn default() -> Self {
        Self {
            dirty: AtomicBool::new(false),
            pending_count: AtomicU64::new(0),
            notify: Notify::new(),
        }
    }
}

impl DebouncedDeduper {
    pub fn mark_dirty(&self, inserted: u64) {
        if inserted == 0 {
            return;
        }
        self.pending_count.fetch_add(inserted, Ordering::SeqCst);
        self.dirty.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }

    /// Flushes any pending debounced dedupe immediately (used on graceful shutdown).
    pub async fn flush_if_dirty(&self, state: &AppState) {
        if !self.dirty.swap(false, Ordering::SeqCst) {
            return;
        }
        let count = self.pending_count.swap(0, Ordering::SeqCst);
        let res = state
            .writer
            .run(|store| {
                let cfg = store.read_dedupe_config()?;
                store.run_dedupe(cfg, false, false, 0, &NoopProgressSink)
            })
            .await;
        if res.is_ok() && count > 0 {
            let _ = state
                .events_tx
                .send(ServerEvent::ScrobbleIngested { count });
        }
    }

    /// Spawns background debounce loop honoring debounce window, 15s max-wait ceiling,
    /// and pausing while import/sync jobs are in flight.
    pub fn spawn_loop(state: Arc<AppState>) {
        let debounce = Duration::from_secs(state.config.scrobble_dedupe_debounce_secs.max(1));
        let ceiling = Duration::from_secs(MAX_WAIT_CEILING_SECS);
        tokio::spawn(async move {
            loop {
                state.deduper.notify.notified().await;
                let first_marked = tokio::time::Instant::now();
                loop {
                    let remaining_ceiling = ceiling.saturating_sub(first_marked.elapsed());
                    let wait = debounce.min(remaining_ceiling);
                    tokio::select! {
                        () = tokio::time::sleep(wait) => break,
                        () = state.deduper.notify.notified() => {
                            if first_marked.elapsed() >= ceiling {
                                break;
                            }
                        }
                    }
                }
                while state.jobs.has_in_flight_jobs() {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                state.deduper.flush_if_dirty(&state).await;
            }
        });
    }
}

#[derive(Debug, Deserialize)]
pub struct SubmitListensPayload {
    pub listen_type: String,
    pub payload: Vec<SubmitListenItem>,
}

#[derive(Debug, Deserialize)]
pub struct SubmitListenItem {
    pub listened_at: Option<i64>,
    pub track_metadata: SubmitTrackMetadata,
}

#[derive(Debug, Deserialize)]
pub struct SubmitTrackMetadata {
    pub artist_name: String,
    pub track_name: String,
    pub release_name: Option<String>,
    #[serde(default)]
    pub additional_info: SubmitAdditionalInfo,
}

#[derive(Debug, Default, Deserialize)]
pub struct SubmitAdditionalInfo {
    pub duration_ms: Option<i64>,
    pub duration: Option<i64>,
    pub recording_mbid: Option<String>,
    pub release_mbid: Option<String>,
    #[serde(default)]
    pub artist_mbids: Vec<String>,
    pub spotify_id: Option<String>,
}

/// `GET /1/validate-token` — ListenBrainz-compatible token validation endpoint.
pub async fn validate_token(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let expected = state.config.scrobble_token.as_deref().unwrap_or("");
    let valid = extract_lb_token(&headers).is_some_and(|tok| ct_eq(tok, expected));
    if valid {
        (
            StatusCode::OK,
            Json(json!({
                "code": 200,
                "message": "Token valid.",
                "valid": true,
                "user_name": state.config.scrobble_user,
            })),
        )
            .into_response()
    } else {
        (
            StatusCode::OK,
            Json(json!({
                "code": 200,
                "message": "Token invalid.",
                "valid": false,
            })),
        )
            .into_response()
    }
}

/// `POST /1/submit-listens` — ListenBrainz-compatible live scrobble ingestion endpoint.
pub async fn submit_listens(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<SubmitListensPayload>,
) -> Response {
    let expected = state.config.scrobble_token.as_deref().unwrap_or("");
    if !extract_lb_token(&headers).is_some_and(|tok| ct_eq(tok, expected)) {
        return lb_err(StatusCode::UNAUTHORIZED, "Invalid authorization token.");
    }
    if body.payload.len() > MAX_SUBMIT_LISTENS {
        return lb_err(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Payload exceeds maximum of 1,000 listens.",
        );
    }

    match body.listen_type.as_str() {
        "playing_now" => {
            let Some(item) = body.payload.first() else {
                return lb_err(
                    StatusCode::BAD_REQUEST,
                    "playing_now requires 1 payload item.",
                );
            };
            if item.listened_at.is_some() {
                return lb_err(
                    StatusCode::BAD_REQUEST,
                    "playing_now payload must omit listened_at.",
                );
            }
            let now = now_utc_secs();
            let np = NowPlayingState {
                artist: item.track_metadata.artist_name.clone(),
                track: item.track_metadata.track_name.clone(),
                album: item.track_metadata.release_name.clone(),
                started_at_utc: now,
                expires_at_utc: now + NOW_PLAYING_TTL_SECS,
            };
            state.set_now_playing(np.clone());
            let _ = state.events_tx.send(ServerEvent::NowPlaying(np));
            (StatusCode::OK, Json(json!({ "status": "ok" }))).into_response()
        }
        "single" | "import" => {
            let mut events = Vec::with_capacity(body.payload.len());
            for item in body.payload {
                let Some(ts) = item.listened_at else {
                    return lb_err(
                        StatusCode::BAD_REQUEST,
                        "single/import listens require listened_at.",
                    );
                };
                events.push(to_raw_event(ts, item.track_metadata));
            }
            let res = state
                .writer
                .run(move |store| {
                    store.record_import_batch(
                        SourceKind::ScrobbleApi,
                        "scrobble_api",
                        &events,
                        0,
                        &[],
                        &NoopProgressSink,
                    )
                })
                .await;
            match res {
                Ok(report) => {
                    state.deduper.mark_dirty(report.events_inserted);
                    (StatusCode::OK, Json(json!({ "status": "ok" }))).into_response()
                }
                Err(_) => lb_err(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Server busy; retry shortly.",
                ),
            }
        }
        _ => lb_err(
            StatusCode::BAD_REQUEST,
            "Unsupported listen_type; expected playing_now, single, or import.",
        ),
    }
}

fn to_raw_event(ts: i64, meta: SubmitTrackMetadata) -> RawEvent {
    let artist_raw = meta.artist_name;
    let track_raw = meta.track_name;
    let album_raw = meta.release_name.filter(|s| !s.trim().is_empty());
    let ms_played = meta.additional_info.duration_ms.or_else(|| {
        meta.additional_info
            .duration
            .map(|s| s.saturating_mul(1000))
    });
    let hash = compute_source_event_hash(&HashInput::ScrobbleApi {
        started_at_utc: ts,
        track_raw: &track_raw,
        artist_raw: &artist_raw,
        album_raw: album_raw.as_deref(),
    });
    RawEvent {
        id: None,
        source: SourceKind::ScrobbleApi,
        source_event_hash: hash,
        started_at_utc: ts,
        ended_at_utc: None,
        ms_played,
        skipped: None,
        artist_norm: normalize_key(&artist_raw),
        track_norm: normalize_key(&track_raw),
        artist_raw,
        album_raw,
        track_raw,
        spotify_uri: meta.additional_info.spotify_id,
        yt_video_id: None,
        recording_mbid: meta.additional_info.recording_mbid,
        release_mbid: meta.additional_info.release_mbid,
        artist_mbid: meta.additional_info.artist_mbids.into_iter().next(),
    }
}

fn extract_lb_token(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    raw.strip_prefix("Token ")
        .or_else(|| raw.strip_prefix("token "))
        .map(str::trim)
}

fn lb_err(status: StatusCode, error: &str) -> Response {
    (
        status,
        Json(json!({ "code": status.as_u16(), "error": error })),
    )
        .into_response()
}

pub(crate) fn now_utc_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
