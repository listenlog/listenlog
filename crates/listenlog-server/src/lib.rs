#![forbid(unsafe_code)]

//! Self-hosted HTTP/SSE server, ListenBrainz-compatible live scrobbler, and embedded Web Console.

pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod export_runner;
pub mod exports_store;
pub mod jobs;
pub mod routes_core;
pub mod routes_export;
pub mod routes_export_jobs;
pub mod routes_import;
pub mod routes_import_batches;
pub mod routes_insights;
pub mod routes_lastfm_auth;
pub mod routes_sync;
pub mod scrobble;
pub mod ui;
pub mod uploads;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderValue, Method, header};
use axum::routing::{delete, get, post, put};
use axum::{Router, middleware};
use listenlog_core::dto::{NowPlayingState, ServerEvent};
use listenlog_io::CredentialsStore;
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;

pub use config::ServerConfig;
pub use db::{READ_POOL_SIZE, ReadPool, WRITER_QUEUE_CAPACITY, WriterHandle, open_server_db};
pub use error::ServerError;

/// Shared application state injected into Axum handlers.
pub struct AppState {
    pub config: ServerConfig,
    pub writer: WriterHandle,
    pub read_pool: ReadPool,
    pub credentials: CredentialsStore,
    pub jobs: Arc<jobs::JobRegistry>,
    pub deduper: scrobble::DebouncedDeduper,
    pub events_tx: broadcast::Sender<ServerEvent>,
    pub shutdown_tx: tokio::sync::watch::Sender<bool>,
    pub interrupted: Arc<AtomicBool>,
    now_playing: Mutex<Option<NowPlayingState>>,
    pub auth_failures: AtomicU32,
}

impl AppState {
    pub fn open(config: ServerConfig) -> Result<Arc<Self>, String> {
        Self::open_with_interrupt(config, Arc::new(AtomicBool::new(false)))
    }

    pub fn open_with_interrupt(
        config: ServerConfig,
        interrupted: Arc<AtomicBool>,
    ) -> Result<Arc<Self>, String> {
        config.validate()?;
        let (writer, read_pool) =
            open_server_db(&config.db_path).map_err(|e| format!("failed opening database: {e}"))?;
        let credentials = CredentialsStore::for_db_path(&config.db_path);
        let (events_tx, _) = broadcast::channel(128);
        let (shutdown_tx, _) = tokio::sync::watch::channel(false);
        Ok(Arc::new(Self {
            config,
            writer,
            read_pool,
            credentials,
            jobs: Arc::new(jobs::JobRegistry::default()),
            deduper: scrobble::DebouncedDeduper::default(),
            events_tx,
            shutdown_tx,
            interrupted,
            now_playing: Mutex::new(None),
            auth_failures: auth::new_auth_failure_counter(),
        }))
    }

    pub fn set_now_playing(&self, np: NowPlayingState) {
        if let Ok(mut guard) = self.now_playing.lock() {
            *guard = Some(np);
        }
    }

    /// Returns the currently active `NowPlayingState` if not yet expired.
    #[must_use]
    pub fn current_now_playing(&self) -> Option<NowPlayingState> {
        let now = scrobble::now_utc_secs();
        let guard = self.now_playing.lock().ok()?;
        guard.clone().filter(|np| np.expires_at_utc > now)
    }
}

/// Builds the Axum router with all `/api/v1/*`, optional `/1/*`, auth/CSRF/CORS, and UI/404 fallback.
pub fn build_router(state: Arc<AppState>) -> Router {
    let import_route = Router::new()
        .route(
            "/imports",
            get(routes_import::get_imports).post(routes_import::post_imports),
        )
        .route("/imports/files", get(uploads::list_import_files))
        .route(
            "/imports/files/{filename}",
            get(uploads::download_import_file),
        )
        .route(
            "/imports/batches/toggle",
            put(routes_import_batches::put_toggle_import_batches),
        )
        .route(
            "/imports/batches/delete",
            post(routes_import_batches::post_delete_import_batches),
        )
        .layer(DefaultBodyLimit::disable());

    let api_routes = Router::new()
        .route(
            "/auth/session",
            post(auth::create_session).delete(auth::delete_session),
        )
        .route("/health", get(routes_core::get_health))
        .route("/doctor", get(routes_insights::get_doctor))
        .route("/stats", get(routes_core::get_stats))
        .route("/insights", get(routes_insights::get_insights))
        .route("/listens", get(routes_core::get_listens))
        .route(
            "/listens/{id}/sources",
            get(routes_core::get_listen_sources),
        )
        .route("/jobs", get(jobs::list_jobs))
        .route("/jobs/{id}", get(jobs::get_job_status))
        .route("/jobs/{id}/cancel", post(jobs::cancel_job))
        .route("/jobs/{id}/events", get(jobs::get_job_events))
        .route("/events", get(jobs::get_server_events))
        .route("/sync/status", get(routes_sync::get_sync_status))
        .route("/sync/credentials", put(routes_sync::put_sync_credentials))
        .route(
            "/sync/connections/{id}",
            delete(routes_sync::delete_sync_connection),
        )
        .route(
            "/sync/lastfm/auth/start",
            post(routes_lastfm_auth::post_lastfm_auth_start),
        )
        .route(
            "/sync/lastfm/auth/finish",
            post(routes_lastfm_auth::post_lastfm_auth_finish),
        )
        .route("/sync/{source}", post(routes_sync::post_sync_source))
        .route("/dedupe/config", get(routes_insights::get_dedupe_config))
        .route("/dedupe/preview", post(routes_core::post_dedupe_preview))
        .route("/dedupe/apply", post(routes_core::post_dedupe_apply))
        .route(
            "/dedupe/overrides",
            get(routes_core::get_dedupe_overrides).post(routes_core::post_dedupe_override),
        )
        .route(
            "/dedupe/overrides/{a}/{b}",
            delete(routes_core::delete_dedupe_override),
        )
        .route("/exports/preview", get(routes_export::get_export_preview))
        .route("/exports/jobs", post(routes_export_jobs::post_export_job))
        .route(
            "/exports/artifacts",
            get(routes_export_jobs::get_export_artifacts),
        )
        .route(
            "/exports/artifacts/{id}/download",
            get(routes_export_jobs::download_export_artifact),
        )
        .route(
            "/exports/artifacts/{id}",
            delete(routes_export_jobs::delete_export_artifact),
        )
        .route(
            "/exports",
            get(routes_export::get_export).post(routes_export::post_export),
        )
        .merge(import_route)
        .layer(middleware::from_fn_with_state(
            Arc::clone(&state),
            auth::api_auth_middleware,
        ));

    let mut router = Router::new().nest("/api/v1", api_routes);

    if state.config.enable_scrobble_api {
        let scrobble_routes = Router::new()
            .route("/validate-token", get(scrobble::validate_token))
            .route(
                "/submit-listens",
                post(scrobble::submit_listens).layer(DefaultBodyLimit::max(1024 * 1024)),
            );
        router = router.nest("/1", scrobble_routes);
    }

    let mut router: Router = router
        .fallback(ui::fallback_handler)
        .with_state(Arc::clone(&state));

    if let Some(ref origin) = state.config.cors_origin
        && let Ok(origin_val) = HeaderValue::from_str(origin)
    {
        let cors = CorsLayer::new()
            .allow_origin(origin_val)
            .allow_credentials(true)
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::DELETE,
                Method::OPTIONS,
            ])
            .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]);
        router = router.layer(cors);
    }

    router
}

/// Starts the TCP listener, debounced scrobble dedupe worker, and serves until graceful shutdown.
pub async fn serve(config: ServerConfig, interrupted: Arc<AtomicBool>) -> Result<(), String> {
    let state = AppState::open_with_interrupt(config, Arc::clone(&interrupted))?;
    db::spawn_startup_orphan_recovery(state.writer.clone());
    if state.config.enable_scrobble_api {
        scrobble::DebouncedDeduper::spawn_loop(Arc::clone(&state));
    }

    let bind = state.config.bind;
    let router = build_router(Arc::clone(&state));

    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|err| format!("failed binding to {bind}: {err}"))?;
    tracing::info!(%bind, "listenlog-server listening");

    let shutdown_tx = state.shutdown_tx.clone();
    let shutdown_flag = Arc::clone(&interrupted);
    let jobs_for_shutdown = Arc::clone(&state.jobs);
    let (drained_tx, drained_rx) = tokio::sync::oneshot::channel::<()>();

    let server_fut = std::future::IntoFuture::into_future(
        axum::serve(listener, router).with_graceful_shutdown(async move {
            shutdown_signal(Arc::clone(&shutdown_flag)).await;
            shutdown_flag.store(true, Ordering::SeqCst);
            jobs_for_shutdown.cancel_all();
            let _ = shutdown_tx.send(true);
            let _ = drained_tx.send(());
        }),
    );

    tokio::pin!(server_fut);
    tokio::select! {
        res = &mut server_fut => {
            res.map_err(|err| format!("server error: {err}"))?;
        }
        _ = async {
            let _ = drained_rx.await;
            tokio::time::sleep(Duration::from_millis(250)).await;
        } => {
            tracing::info!("shutdown grace period elapsed; closing idle connections");
        }
    }

    // Flush any pending debounced scrobble dedupe before exiting.
    state.deduper.flush_if_dirty(&state).await;
    Ok(())
}

async fn shutdown_signal(interrupted: Arc<std::sync::atomic::AtomicBool>) {
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    let flag_poll = async {
        while !interrupted.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    };
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = flag_poll => {},
        () = ctrl_c => {},
        () = terminate => {},
    }
}

#[cfg(test)]
mod tests_core;
#[cfg(test)]
mod tests_jobs_scrobble;
