use std::str::FromStr;
use std::sync::Arc;

use axum::Json;
use axum::extract::{Extension, Path, Query, RawQuery, State};
use axum::http::StatusCode;
use listenlog_core::dto::{
    DedupeOverrideEntry, DedupeOverrideRequest, DedupeReport, HealthResponse, LibraryStats,
    ListenProvenance, ListensPage,
};
use listenlog_core::exporters::parse_date_bound;
use listenlog_core::{DedupeConfig, NoopProgressSink, SourceKind};
use listenlog_store_sqlite::{
    CURRENT_SCHEMA_VERSION, KeysetCursor, ListenPageFilter, ListenSortOrder,
};
use serde::Deserialize;

use crate::AppState;
use crate::auth::CallerAuth;
use crate::error::ServerError;

#[derive(Debug, Deserialize)]
pub struct StatsQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub top: Option<usize>,
}

/// `GET /api/v1/health` — unauthenticated probe; includes counts only when privileged.
pub async fn get_health(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<CallerAuth>,
) -> Result<Json<HealthResponse>, ServerError> {
    let scrobble_enabled = state.config.enable_scrobble_api;
    if !auth.privileged {
        return Ok(Json(HealthResponse {
            status: "ok".to_string(),
            user_version: CURRENT_SCHEMA_VERSION,
            raw_count: None,
            listen_count: None,
            scrobble_api_enabled: None,
        }));
    }
    let (user_version, (raw_count, listen_count)) = state
        .read_pool
        .run(|store| Ok((store.schema_version()?, store.query_health_counts()?)))
        .await?;
    Ok(Json(HealthResponse {
        status: "ok".to_string(),
        user_version,
        raw_count: Some(raw_count),
        listen_count: Some(listen_count),
        scrobble_api_enabled: Some(scrobble_enabled),
    }))
}

/// `GET /api/v1/stats` — aggregate metrics, per-source breakdown, and UTC `YYYY-MM` histogram.
pub async fn get_stats(
    State(state): State<Arc<AppState>>,
    Query(q): Query<StatsQuery>,
) -> Result<Json<LibraryStats>, ServerError> {
    let from_utc = q
        .from
        .as_deref()
        .map(|s| parse_date_bound(s, false))
        .transpose()?;
    let to_utc =
        q.to.as_deref()
            .map(|s| parse_date_bound(s, true))
            .transpose()?;
    let top = q.top.unwrap_or(10).clamp(1, 100);
    let stats = state
        .read_pool
        .run(move |store| store.query_stats(from_utc, to_utc, top))
        .await?;
    Ok(Json(stats))
}

/// `GET /api/v1/listens` — keyset-paginated listens supporting repeatable `source` params.
pub async fn get_listens(
    State(state): State<Arc<AppState>>,
    RawQuery(raw_query): RawQuery,
) -> Result<Json<ListensPage>, ServerError> {
    let filter = parse_listens_query(raw_query.as_deref().unwrap_or(""))?;
    let page = state
        .read_pool
        .run(move |store| store.query_listens_page(&filter))
        .await?;
    Ok(Json(page))
}

/// `GET /api/v1/listens/:id/sources` — provenance inspector for a canonical listen.
pub async fn get_listen_sources(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<Json<ListenProvenance>, ServerError> {
    let prov = state
        .read_pool
        .run(move |store| store.query_listen_provenance(id))
        .await?
        .ok_or_else(|| ServerError::NotFound(format!("listen {id} not found")))?;
    Ok(Json(prov))
}

/// `POST /api/v1/dedupe/preview` — dry-run dedupe without mutating `listens`.
pub async fn post_dedupe_preview(
    State(state): State<Arc<AppState>>,
    Json(req): Json<listenlog_core::dto::DedupeRequest>,
) -> Result<Json<DedupeReport>, ServerError> {
    let report = state
        .writer
        .run(move |store| {
            let cfg = merge_dedupe_config(store.read_dedupe_config()?, &req)?;
            store.run_dedupe(cfg, true, false, 25, &NoopProgressSink)
        })
        .await?;
    Ok(Json(report))
}

/// `POST /api/v1/dedupe/apply` — commits dedupe rebuild and optionally saves defaults.
pub async fn post_dedupe_apply(
    State(state): State<Arc<AppState>>,
    Json(req): Json<listenlog_core::dto::DedupeRequest>,
) -> Result<Json<DedupeReport>, ServerError> {
    let save = req.save_defaults.unwrap_or(false);
    let report = state
        .writer
        .run(move |store| {
            let cfg = merge_dedupe_config(store.read_dedupe_config()?, &req)?;
            store.run_dedupe(cfg, false, save, 25, &NoopProgressSink)
        })
        .await?;
    Ok(Json(report))
}

/// `GET /api/v1/dedupe/overrides` — lists durable manual `dedupe_overrides`.
pub async fn get_dedupe_overrides(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<DedupeOverrideEntry>>, ServerError> {
    let items = state
        .read_pool
        .run(|store| store.list_dedupe_overrides())
        .await?;
    Ok(Json(items))
}

/// `POST /api/v1/dedupe/overrides` — upserts a durable manual override (`201 Created`).
pub async fn post_dedupe_override(
    State(state): State<Arc<AppState>>,
    Json(req): Json<DedupeOverrideRequest>,
) -> Result<(StatusCode, Json<DedupeOverrideEntry>), ServerError> {
    if req.raw_event_id_a == req.raw_event_id_b {
        return Err(ServerError::BadRequest(
            "raw_event_id_a and raw_event_id_b must be distinct".to_string(),
        ));
    }
    let entry = state
        .writer
        .run(move |store| {
            store.upsert_dedupe_override(req.raw_event_id_a, req.raw_event_id_b, req.action)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

/// `DELETE /api/v1/dedupe/overrides/:a/:b` — removes a durable manual override (`204`).
pub async fn delete_dedupe_override(
    State(state): State<Arc<AppState>>,
    Path((a, b)): Path<(i64, i64)>,
) -> Result<StatusCode, ServerError> {
    let removed = state
        .writer
        .run(move |store| store.remove_dedupe_override(a, b))
        .await?;
    if !removed {
        return Err(ServerError::NotFound(format!(
            "override ({a}, {b}) not found"
        )));
    }
    Ok(StatusCode::NO_CONTENT)
}

fn merge_dedupe_config(
    mut cfg: DedupeConfig,
    req: &listenlog_core::dto::DedupeRequest,
) -> Result<DedupeConfig, listenlog_store_sqlite::StoreError> {
    if let Some(v) = req.window_secs {
        cfg.window_secs = v as i64;
    }
    if let Some(v) = req.grace_secs {
        cfg.grace_secs = v as i64;
    }
    if let Some(v) = req.same_source_secs {
        cfg.same_source_secs = v as i64;
    }
    if let Some(v) = req.coalesce_paused_secs {
        cfg.coalesce_paused_secs = v as i64;
    }
    if let Some(v) = req.fuzzy {
        cfg.fuzzy_enabled = v;
    }
    if let Some(v) = req.fuzzy_threshold {
        if !(0.0..=1.0).contains(&v) {
            return Err(listenlog_store_sqlite::StoreError::InvalidData(
                "fuzzy_threshold must be in [0.0, 1.0]".to_string(),
            ));
        }
        cfg.fuzzy_threshold = v;
    }
    Ok(cfg)
}

fn parse_listens_query(raw: &str) -> Result<ListenPageFilter, ServerError> {
    let mut filter = ListenPageFilter {
        limit: 100,
        ..Default::default()
    };
    for (k, v) in parse_query_pairs(raw) {
        if v.is_empty() {
            continue;
        }
        match k.as_str() {
            "cursor" => filter.cursor = Some(KeysetCursor::decode(&v)?),
            "limit" => {
                let parsed = v
                    .parse::<usize>()
                    .map_err(|_| ServerError::BadRequest(format!("invalid limit '{v}'")))?;
                filter.limit = parsed.clamp(1, 500);
            }
            "sort" => {
                filter.sort = match v.as_str() {
                    "started_at_desc" => ListenSortOrder::StartedAtDesc,
                    "started_at_asc" => ListenSortOrder::StartedAtAsc,
                    other => {
                        return Err(ServerError::BadRequest(format!(
                            "unsupported sort '{other}'; expected started_at_desc or started_at_asc"
                        )));
                    }
                };
            }
            "q" => filter.q = Some(v),
            "artist" => filter.artist_norm = Some(v),
            "source" => {
                let src = SourceKind::from_str(&v)?;
                filter.sources.push(src);
            }
            "from" => filter.from_utc = Some(parse_date_bound(&v, false)?),
            "to" => filter.to_utc = Some(parse_date_bound(&v, true)?),
            _ => {}
        }
    }
    Ok(filter)
}

pub(crate) fn parse_query_pairs(raw: &str) -> Vec<(String, String)> {
    raw.split('&')
        .filter(|s| !s.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(k), percent_decode(v))
        })
        .collect()
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
