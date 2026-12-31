use std::collections::{HashMap, HashSet, VecDeque};
use std::convert::Infallible;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Path, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::stream::Stream;
use listenlog_core::dto::{
    JobKind, JobStatus, JobStatusResponse, NowPlayingState, ProgressEvent, ServerEvent,
};
use listenlog_core::{ProgressSink, SourceKind};
use tokio::sync::broadcast;

use crate::AppState;
use crate::error::ServerError;

const MAX_RETAINED_JOBS: usize = 32;
const JOB_RETENTION_SECS: u64 = 15 * 60;
const MAX_CONCURRENT_EXPORTS: usize = 2;

struct JobRecord {
    id: String,
    kind: JobKind,
    status: JobStatus,
    last_progress: Option<ProgressEvent>,
    error: Option<String>,
    finished_at: Option<Instant>,
    cancel: Arc<AtomicBool>,
    tx: broadcast::Sender<ProgressEvent>,
}

/// Bounded 32-job in-memory registry with 15-min retention and concurrency guards.
pub struct JobRegistry {
    next_id: AtomicU64,
    jobs: Mutex<VecDeque<JobRecord>>,
    active_import: AtomicBool,
    active_syncs: Mutex<HashSet<SourceKind>>,
    active_exports: Mutex<HashMap<String, String>>,
    in_flight_jobs: AtomicUsize,
}

impl Default for JobRegistry {
    fn default() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            jobs: Mutex::new(VecDeque::with_capacity(MAX_RETAINED_JOBS)),
            active_import: AtomicBool::new(false),
            active_syncs: Mutex::new(HashSet::new()),
            active_exports: Mutex::new(HashMap::new()),
            in_flight_jobs: AtomicUsize::new(0),
        }
    }
}

impl JobRegistry {
    pub fn try_acquire_import(&self) -> bool {
        if self
            .active_import
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            self.in_flight_jobs.fetch_add(1, Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn release_import(&self) {
        self.active_import.store(false, Ordering::SeqCst);
        self.in_flight_jobs.fetch_sub(1, Ordering::SeqCst);
    }

    pub fn try_acquire_sync(&self, source: SourceKind) -> bool {
        if let Ok(mut guard) = self.active_syncs.lock()
            && guard.insert(source)
        {
            self.in_flight_jobs.fetch_add(1, Ordering::SeqCst);
            return true;
        }
        false
    }

    pub fn release_sync(&self, source: SourceKind) {
        if let Ok(mut guard) = self.active_syncs.lock() {
            guard.remove(&source);
        }
        self.in_flight_jobs.fetch_sub(1, Ordering::SeqCst);
    }

    pub fn find_running_export(&self, fingerprint: &str) -> Option<String> {
        self.active_exports
            .lock()
            .ok()
            .and_then(|g| g.get(fingerprint).cloned())
    }

    pub fn try_acquire_export(&self, fingerprint: &str, job_id: &str) -> bool {
        if let Ok(mut guard) = self.active_exports.lock() {
            if guard.len() >= MAX_CONCURRENT_EXPORTS && !guard.contains_key(fingerprint) {
                return false;
            }
            guard.insert(fingerprint.to_string(), job_id.to_string());
            self.in_flight_jobs.fetch_add(1, Ordering::SeqCst);
            return true;
        }
        false
    }

    pub fn release_export(&self, fingerprint: &str) {
        if let Ok(mut guard) = self.active_exports.lock()
            && guard.remove(fingerprint).is_some()
        {
            self.in_flight_jobs.fetch_sub(1, Ordering::SeqCst);
        }
    }

    #[must_use]
    pub fn has_in_flight_jobs(&self) -> bool {
        self.in_flight_jobs.load(Ordering::SeqCst) > 0
    }

    pub fn create(&self, kind: JobKind) -> String {
        self.create_with_cancel(kind).0
    }

    pub fn create_with_cancel(&self, kind: JobKind) -> (String, Arc<AtomicBool>) {
        let id = format!("job-{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        let (tx, _) = broadcast::channel(64);
        let cancel = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = self.jobs.lock() {
            prune_expired(&mut guard);
            while guard.len() >= MAX_RETAINED_JOBS {
                guard.pop_front();
            }
            guard.push_back(JobRecord {
                id: id.clone(),
                kind,
                status: JobStatus::Running,
                last_progress: None,
                error: None,
                finished_at: None,
                cancel: Arc::clone(&cancel),
                tx,
            });
        }
        (id, cancel)
    }

    pub fn cancel(&self, job_id: &str) -> Option<JobStatusResponse> {
        let mut guard = self.jobs.lock().ok()?;
        prune_expired(&mut guard);
        let job = guard.iter().find(|j| j.id == job_id)?;
        job.cancel.store(true, Ordering::SeqCst);
        Some(JobStatusResponse {
            job_id: job.id.clone(),
            kind: job.kind,
            status: job.status,
            progress: job.last_progress.clone(),
            error: job.error.clone(),
        })
    }

    pub fn cancel_all(&self) {
        if let Ok(guard) = self.jobs.lock() {
            for job in guard.iter() {
                job.cancel.store(true, Ordering::SeqCst);
            }
        }
    }

    pub fn emit(&self, job_id: &str, event: ProgressEvent) {
        if let Ok(mut guard) = self.jobs.lock()
            && let Some(job) = guard.iter_mut().find(|j| j.id == job_id)
        {
            match &event {
                ProgressEvent::JobCompleted { .. } => {
                    job.status = JobStatus::Completed;
                    job.finished_at = Some(Instant::now());
                }
                ProgressEvent::JobFailed { error } => {
                    job.status = JobStatus::Failed;
                    job.error = Some(error.clone());
                    job.finished_at = Some(Instant::now());
                }
                _ => {}
            }
            job.last_progress = Some(event.clone());
            let _ = job.tx.send(event);
        }
    }

    pub fn list(&self) -> Vec<JobStatusResponse> {
        let Ok(mut guard) = self.jobs.lock() else {
            return Vec::new();
        };
        prune_expired(&mut guard);
        guard
            .iter()
            .rev()
            .map(|j| JobStatusResponse {
                job_id: j.id.clone(),
                kind: j.kind,
                status: j.status,
                progress: j.last_progress.clone(),
                error: j.error.clone(),
            })
            .collect()
    }

    pub fn snapshot(&self, job_id: &str) -> Option<JobStatusResponse> {
        let mut guard = self.jobs.lock().ok()?;
        prune_expired(&mut guard);
        guard
            .iter()
            .find(|j| j.id == job_id)
            .map(|j| JobStatusResponse {
                job_id: j.id.clone(),
                kind: j.kind,
                status: j.status,
                progress: j.last_progress.clone(),
                error: j.error.clone(),
            })
    }

    pub fn subscribe(
        &self,
        job_id: &str,
    ) -> Option<(
        Option<ProgressEvent>,
        JobStatus,
        broadcast::Receiver<ProgressEvent>,
    )> {
        let mut guard = self.jobs.lock().ok()?;
        prune_expired(&mut guard);
        guard
            .iter()
            .find(|j| j.id == job_id)
            .map(|j| (j.last_progress.clone(), j.status, j.tx.subscribe()))
    }
}

fn prune_expired(jobs: &mut VecDeque<JobRecord>) {
    let ttl = Duration::from_secs(JOB_RETENTION_SECS);
    jobs.retain(|j| j.finished_at.is_none_or(|t| t.elapsed() < ttl));
}

/// `ProgressSink` adapter routing progress telemetry into a tracked `JobRegistry` entry.
pub struct JobProgressSink {
    registry: Arc<JobRegistry>,
    job_id: String,
}

impl JobProgressSink {
    #[must_use]
    pub fn new(registry: Arc<JobRegistry>, job_id: String) -> Self {
        Self { registry, job_id }
    }
}

impl ProgressSink for JobProgressSink {
    fn emit(&self, event: ProgressEvent) {
        self.registry.emit(&self.job_id, event);
    }
}

/// `GET /api/v1/jobs` — lists active and recently retained jobs (newest first) for SSE reattachment.
pub async fn list_jobs(State(state): State<Arc<AppState>>) -> Json<Vec<JobStatusResponse>> {
    Json(state.jobs.list())
}

/// `GET /api/v1/jobs/:id` — snapshot of a running or recently finished background job.
pub async fn get_job_status(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<JobStatusResponse>, ServerError> {
    let snap = state
        .jobs
        .snapshot(&id)
        .ok_or_else(|| ServerError::NotFound(format!("job '{id}' not found")))?;
    Ok(Json(snap))
}

/// `POST /api/v1/jobs/:id/cancel` — signals cooperative cancellation for a running job.
pub async fn cancel_job(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<JobStatusResponse>, ServerError> {
    let snap = state
        .jobs
        .cancel(&id)
        .ok_or_else(|| ServerError::NotFound(format!("job '{id}' not found")))?;
    Ok(Json(snap))
}

/// `GET /api/v1/jobs/:id/events` — SSE stream with immediate snapshot/terminal event & 15s keep-alive.
pub async fn get_job_events(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, ServerError> {
    let (initial, status, mut rx) = state
        .jobs
        .subscribe(&id)
        .ok_or_else(|| ServerError::NotFound(format!("job '{id}' not found")))?;

    let shutdown_rx = state.shutdown_tx.subscribe();
    let stream = async_stream(initial, status, &mut rx, shutdown_rx);
    Ok(Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    ))
}

fn async_stream(
    initial: Option<ProgressEvent>,
    status: JobStatus,
    rx: &mut broadcast::Receiver<ProgressEvent>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> impl Stream<Item = Result<Event, Infallible>> + use<> {
    let mut rx = rx.resubscribe();
    let (tx, out_rx) = tokio::sync::mpsc::channel::<Result<Event, Infallible>>(32);
    tokio::spawn(async move {
        if let Some(ev) = initial {
            let name = sse_progress_event_name(&ev);
            if let Ok(json) = serde_json::to_string(&ev) {
                let _ = tx.send(Ok(Event::default().event(name).data(json))).await;
            }
            if status != JobStatus::Running {
                return;
            }
        }
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => break,
                msg = rx.recv() => match msg {
                    Ok(ev) => {
                        let terminal = matches!(
                            ev,
                            ProgressEvent::JobCompleted { .. } | ProgressEvent::JobFailed { .. }
                        );
                        let name = sse_progress_event_name(&ev);
                        if let Ok(json) = serde_json::to_string(&ev)
                            && tx
                                .send(Ok(Event::default().event(name).data(json)))
                                .await
                                .is_err()
                        {
                            break;
                        }
                        if terminal {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    });
    tokio_stream::wrappers::ReceiverStream::new(out_rx)
}

fn sse_progress_event_name(ev: &ProgressEvent) -> &'static str {
    match ev {
        ProgressEvent::JobCompleted { .. } => "completed",
        ProgressEvent::JobFailed { .. } => "failed",
        _ => "progress",
    }
}

/// `GET /api/v1/events` — broadcast SSE stream emitting active `NowPlayingState` on connect,
/// `ScrobbleIngested` after dedupe commits, and Phase 3b `EntityEnriched` events.
pub async fn get_server_events(
    State(state): State<Arc<AppState>>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let mut rx = state.events_tx.subscribe();
    let mut shutdown_rx = state.shutdown_tx.subscribe();
    let active_np: Option<NowPlayingState> = state.current_now_playing();
    let (tx, out_rx) = tokio::sync::mpsc::channel::<Result<Event, Infallible>>(32);

    tokio::spawn(async move {
        if let Some(np) = active_np
            && let Ok(json) = serde_json::to_string(&ServerEvent::NowPlaying(np))
        {
            let _ = tx
                .send(Ok(Event::default().event("now_playing").data(json)))
                .await;
        }
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => break,
                msg = rx.recv() => match msg {
                    Ok(ev) => {
                        let name = match &ev {
                            ServerEvent::NowPlaying(_) => "now_playing",
                            ServerEvent::ScrobbleIngested { .. } => "scrobble_ingested",
                            ServerEvent::EntityEnriched { .. } => "entity_enriched",
                        };
                        if let Ok(json) = serde_json::to_string(&ev)
                            && tx
                                .send(Ok(Event::default().event(name).data(json)))
                                .await
                                .is_err()
                        {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    });

    Sse::new(tokio_stream::wrappers::ReceiverStream::new(out_rx)).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    )
}
