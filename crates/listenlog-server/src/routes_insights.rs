use std::sync::Arc;

use axum::Json;
use axum::extract::{Query, State};
use listenlog_core::DedupeConfig;
use listenlog_core::dto::{DoctorReport, LibraryInsights};
use listenlog_core::exporters::parse_date_bound;
use serde::Deserialize;

use crate::AppState;
use crate::error::ServerError;

#[derive(Debug, Deserialize)]
pub struct InsightsQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub tz_offset_mins: Option<i32>,
}

/// `GET /api/v1/insights` — behavioral listening telemetry (circadian, streaks, discovery, sessions).
pub async fn get_insights(
    State(state): State<Arc<AppState>>,
    Query(q): Query<InsightsQuery>,
) -> Result<Json<LibraryInsights>, ServerError> {
    let from_utc = q
        .from
        .as_deref()
        .map(|s| parse_date_bound(s, false))
        .transpose()?;
    let to_utc =
        q.to.as_deref()
            .map(|s| parse_date_bound(s, true))
            .transpose()?;
    let tz_offset_mins = q.tz_offset_mins.unwrap_or(0);
    let insights = state
        .read_pool
        .run(move |store| store.query_insights(from_utc, to_utc, tz_offset_mins))
        .await?;
    Ok(Json(insights))
}

/// `GET /api/v1/dedupe/config` — returns currently saved deduplication defaults from `db_meta`.
pub async fn get_dedupe_config(
    State(state): State<Arc<AppState>>,
) -> Result<Json<DedupeConfig>, ServerError> {
    let cfg = state
        .read_pool
        .run(|store| store.read_dedupe_config())
        .await?;
    Ok(Json(cfg))
}

/// `GET /api/v1/doctor` — runs SQLite integrity, WAL size, orphan, and stale batch audit.
pub async fn get_doctor(
    State(state): State<Arc<AppState>>,
) -> Result<Json<DoctorReport>, ServerError> {
    let db_path = state.config.db_path.clone();
    let report = state
        .read_pool
        .run(move |store| store.run_doctor(Some(&db_path)))
        .await?;
    Ok(Json(report))
}
