use std::io::Read;
use std::str::FromStr;
use std::sync::Arc;

use axum::Json;
use axum::body::Body;
use axum::extract::{RawQuery, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::Response;
use listenlog_core::dto::{ExportConfig, ExportPreview, ExportRequest};
use listenlog_core::exporters::{
    JsonArrayStreamWriter, parse_date_bound, write_csv_chunk, write_csv_header,
    write_listenbrainz_jsonl_chunk,
};
use listenlog_core::{ExportFormat, SourceKind};
use listenlog_io::{IoError, spool_export_zip_pages};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use crate::AppState;
use crate::error::ServerError;
use crate::routes_core::parse_query_pairs;

const EXPORT_PAGE_SIZE: usize = 5_000;

/// `GET /api/v1/exports/preview` — returns matching listen count and estimated byte size.
pub async fn get_export_preview(
    State(state): State<Arc<AppState>>,
    RawQuery(raw): RawQuery,
) -> Result<Json<ExportPreview>, ServerError> {
    let req = parse_export_query(raw.as_deref().unwrap_or(""))?;
    let cfg = build_export_config(&req)?;
    let preview = state
        .read_pool
        .run(move |store| store.query_export_preview(&cfg))
        .await?;
    Ok(Json(preview))
}

/// `GET /api/v1/exports` — query-param streaming export for native `<a download>` browser links.
pub async fn get_export(
    State(state): State<Arc<AppState>>,
    RawQuery(raw): RawQuery,
) -> Result<Response, ServerError> {
    let req = parse_export_query(raw.as_deref().unwrap_or(""))?;
    execute_export(state, req).await
}

/// `POST /api/v1/exports` — JSON-body streaming export.
pub async fn post_export(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ExportRequest>,
) -> Result<Response, ServerError> {
    execute_export(state, req).await
}

async fn execute_export(state: Arc<AppState>, req: ExportRequest) -> Result<Response, ServerError> {
    let cfg = build_export_config(&req)?;
    let prefix = if cfg.sources.len() == 1 {
        format!("listenlog-{}", cfg.sources[0].as_str())
    } else {
        "listenlog-export".to_string()
    };
    match cfg.format {
        ExportFormat::Aurral | ExportFormat::SpotifyExtended => {
            stream_spooled_zip(state, cfg).await
        }
        ExportFormat::Listenbrainz | ExportFormat::Koito => stream_chunked_flat(
            state,
            cfg,
            "application/x-ndjson",
            format!("{prefix}.jsonl"),
        ),
        ExportFormat::Csv => stream_chunked_flat(
            state,
            cfg,
            "text/csv; charset=utf-8",
            format!("{prefix}.csv"),
        ),
        ExportFormat::Json => {
            stream_chunked_flat(state, cfg, "application/json", format!("{prefix}.json"))
        }
    }
}

async fn stream_spooled_zip(
    state: Arc<AppState>,
    cfg: ExportConfig,
) -> Result<Response, ServerError> {
    let filename = match cfg.format {
        ExportFormat::Aurral => "listenlog-aurral-export.zip",
        _ => "listenlog-spotify-extended-export.zip",
    };

    let read_pool = state.read_pool.clone();
    let cfg_clone = cfg.clone();
    let tmp =
        tokio::task::spawn_blocking(move || {
            let rt = tokio::runtime::Handle::current();
            spool_export_zip_pages(&cfg_clone, |after| {
                let pool = read_pool.clone();
                let c = cfg_clone.clone();
                rt.block_on(pool.run(move |store| {
                    store.query_listens_for_export_page(&c, after, EXPORT_PAGE_SIZE)
                }))
                .map_err(|err| IoError::Api(format!("export query failed: {err:?}")))
            })
        })
        .await
        .map_err(|err| ServerError::Internal(format!("zip spool task failed: {err}")))?
        .map_err(ServerError::from)?
        .0;

    let file_len = tmp
        .as_file()
        .metadata()
        .map_err(|err| ServerError::Internal(err.to_string()))?
        .len();

    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, std::io::Error>>(8);
    tokio::task::spawn_blocking(move || {
        let mut tmp_file = tmp;
        let _ = std::io::Seek::seek(tmp_file.as_file_mut(), std::io::SeekFrom::Start(0));
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match tmp_file.as_file_mut().read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if tx.blocking_send(Ok(buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
                Err(err) => {
                    let _ = tx.blocking_send(Err(err));
                    break;
                }
            }
        }
    });

    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/zip")
        .header(header::CONTENT_LENGTH, file_len.to_string())
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{filename}\""),
        )
        .body(Body::from_stream(ReceiverStream::new(rx)))
        .map_err(|err| ServerError::Internal(err.to_string()))?;
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(resp)
}

fn stream_chunked_flat(
    state: Arc<AppState>,
    cfg: ExportConfig,
    content_type: &'static str,
    filename: String,
) -> Result<Response, ServerError> {
    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, std::io::Error>>(8);
    let read_pool = state.read_pool.clone();

    tokio::spawn(async move {
        let mut after: Option<(i64, i64)> = None;
        let mut json_started = false;
        let mut json_count = 0u64;

        if cfg.format == ExportFormat::Csv {
            let mut hdr = Vec::new();
            if write_csv_header(&mut hdr).is_ok() && tx.send(Ok(hdr)).await.is_err() {
                return;
            }
        }

        loop {
            let c = cfg.clone();
            let page = match read_pool
                .run(move |store| store.query_listens_for_export_page(&c, after, EXPORT_PAGE_SIZE))
                .await
            {
                Ok(rows) => rows,
                Err(_) => break,
            };
            if page.is_empty() {
                break;
            }
            after = page.last().map(|l| (l.started_at_utc, l.id));

            let mut buf = Vec::new();
            let write_res = match cfg.format {
                ExportFormat::Listenbrainz | ExportFormat::Koito => {
                    write_listenbrainz_jsonl_chunk(&page, &cfg, &mut buf).map(|_| ())
                }
                ExportFormat::Csv => write_csv_chunk(&page, &cfg, &mut buf).map(|_| ()),
                ExportFormat::Json => {
                    if !json_started {
                        buf.push(b'[');
                        json_started = true;
                    }
                    let mut chunk_buf = Vec::new();
                    let mut jw = JsonArrayStreamWriter::new(&mut chunk_buf);
                    let res = jw.write_chunk(&page, &cfg);
                    if let Ok(added) = res
                        && added > 0
                    {
                        if json_count > 0 {
                            buf.push(b',');
                        }
                        if chunk_buf.first() == Some(&b'[') {
                            buf.extend_from_slice(&chunk_buf[1..]);
                        }
                        json_count += added;
                    }
                    Ok(())
                }
                ExportFormat::Aurral | ExportFormat::SpotifyExtended => Ok(()),
            };
            if write_res.is_err() || (!buf.is_empty() && tx.send(Ok(buf)).await.is_err()) {
                return;
            }
        }

        if cfg.format == ExportFormat::Json {
            let closing = if json_started {
                b"]".to_vec()
            } else {
                b"[]".to_vec()
            };
            let _ = tx.send(Ok(closing)).await;
        }
    });

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{filename}\""),
        )
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from_stream(ReceiverStream::new(rx)))
        .map_err(|err| ServerError::Internal(err.to_string()))
}

pub(crate) fn build_export_config(req: &ExportRequest) -> Result<ExportConfig, ServerError> {
    let mut cfg = ExportConfig::for_format(req.format);
    if let Some(ref raw) = req.from {
        cfg.from_utc = Some(parse_date_bound(raw, false)?);
    }
    if let Some(ref raw) = req.to {
        cfg.to_utc = Some(parse_date_bound(raw, true)?);
    }
    if let Some(ref sources) = req.sources {
        cfg.sources = sources.clone();
    }
    if let Some(min_ms) = req.min_ms {
        cfg.min_ms = min_ms as i64;
    }
    if let Some(default_ms) = req.default_ms {
        cfg.default_ms = Some(default_ms as i64);
    }
    if let Some(excl) = req.exclude_skipped {
        cfg.exclude_skipped = excl;
    }
    Ok(cfg)
}

fn parse_export_query(raw: &str) -> Result<ExportRequest, ServerError> {
    let mut format: Option<ExportFormat> = None;
    let mut from = None;
    let mut to = None;
    let mut sources = Vec::new();
    let mut min_ms = None;
    let mut default_ms = None;
    let mut exclude_skipped = None;

    for (k, v) in parse_query_pairs(raw) {
        if v.is_empty() {
            continue;
        }
        match k.as_str() {
            "format" => format = Some(ExportFormat::from_str(&v)?),
            "from" => from = Some(v),
            "to" => to = Some(v),
            "source" | "sources" => sources.push(SourceKind::from_str(&v)?),
            "min_ms" => {
                min_ms = Some(
                    v.parse::<u64>()
                        .map_err(|_| ServerError::BadRequest(format!("invalid min_ms '{v}'")))?,
                );
            }
            "default_ms" => {
                default_ms =
                    Some(v.parse::<u64>().map_err(|_| {
                        ServerError::BadRequest(format!("invalid default_ms '{v}'"))
                    })?);
            }
            "exclude_skipped" => {
                exclude_skipped = Some(matches!(v.as_str(), "1" | "true" | "yes"));
            }
            _ => {}
        }
    }

    let format = format.ok_or_else(|| {
        ServerError::BadRequest("missing required 'format' query parameter".to_string())
    })?;
    Ok(ExportRequest {
        format,
        from,
        to,
        sources: (!sources.is_empty()).then_some(sources),
        min_ms,
        default_ms,
        exclude_skipped,
        raw_only: None,
    })
}
