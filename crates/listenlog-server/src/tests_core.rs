use std::net::SocketAddr;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use listenlog_core::dto::{HealthResponse, ListensPage};
use listenlog_core::parsers::{InputFormat, parse_reader};
use listenlog_core::{DedupeConfig, NoopProgressSink, SourceKind};
use listenlog_store_sqlite::SqliteStore;
use tower::ServiceExt;

use crate::{AppState, ServerConfig, build_router};

fn test_config(db_path: std::path::PathBuf, bind: &str, api_token: Option<&str>) -> ServerConfig {
    ServerConfig {
        db_path,
        bind: bind.parse::<SocketAddr>().expect("addr"),
        enable_scrobble_api: false,
        scrobble_dedupe_debounce_secs: 3,
        no_ui: false,
        cors_origin: None,
        trust_proxy: false,
        max_upload_mb: 256,
        unsafe_no_auth: false,
        api_token: api_token.map(String::from),
        scrobble_token: None,
        scrobble_user: "listenlog".to_string(),
    }
}

fn seed_db(path: &std::path::Path) {
    let mut store = SqliteStore::open(path).expect("open");
    let csv = concat!(
        "artist,album,track,date\n",
        "Radiohead,OK Computer,Airbag,01 Jan 2024 10:00\n",
        "Pink Floyd,Animals,Dogs,02 Feb 2024 12:00\n",
    );
    let parsed = parse_reader(InputFormat::LastfmCsv, "seed.csv", csv.as_bytes()).expect("parse");
    store
        .record_import_batch(
            SourceKind::Lastfm,
            "seed.csv",
            &parsed.events,
            0,
            &[],
            &NoopProgressSink,
        )
        .expect("import");
    store
        .run_dedupe(DedupeConfig::default(), false, false, 0, &NoopProgressSink)
        .expect("dedupe");
}

#[tokio::test]
async fn non_loopback_auth_cookie_exchange_and_health_privacy() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = dir.path().join("srv.sqlite");
    seed_db(&db);

    // Non-loopback without token fails closed.
    assert!(
        test_config(db.clone(), "0.0.0.0:8787", None)
            .validate()
            .is_err()
    );

    let mut cfg = test_config(db, "0.0.0.0:8787", Some("topsecret"));
    cfg.cors_origin = Some("https://console.example.com".to_string());
    let app = build_router(AppState::open(cfg).expect("open"));

    // Unauthenticated /health omits counts.
    let resp = app
        .clone()
        .oneshot(
            Request::get("/api/v1/health")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 10_000)
        .await
        .expect("body");
    let health: HealthResponse = serde_json::from_slice(&bytes).expect("json");
    assert!(health.listen_count.is_none());

    // Unauthenticated /listens -> 401.
    let resp = app
        .clone()
        .oneshot(
            Request::get("/api/v1/listens")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // Exchange token for SameSite=None; Secure cookie (cross-site HTTPS CORS).
    let login = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/auth/session")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"token":"topsecret"}"#))
        .expect("req");
    let resp = app.clone().oneshot(login).await.expect("resp");
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    let set_cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .expect("cookie")
        .to_str()
        .expect("str")
        .to_string();
    assert!(set_cookie.contains("SameSite=None; Secure"));
    let cookie_kv = set_cookie.split(';').next().expect("kv");

    // Cookie authenticates GET /listens.
    let req = Request::builder()
        .uri("/api/v1/listens?limit=1")
        .header(header::COOKIE, cookie_kv)
        .body(Body::empty())
        .expect("req");
    let resp = app.clone().oneshot(req).await.expect("resp");
    assert_eq!(resp.status(), StatusCode::OK);
    let page: ListensPage = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), 10_000)
            .await
            .expect("b"),
    )
    .expect("json");
    assert_eq!(page.items.len(), 1);
    assert!(page.has_more);

    // Cross-site mutation without matching Origin is rejected (403).
    let bad_mut = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/dedupe/preview")
        .header(header::COOKIE, cookie_kv)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .expect("req");
    let resp = app.clone().oneshot(bad_mut).await.expect("resp");
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn loopback_host_csrf_and_streaming_exports_and_404_shapes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = dir.path().join("lb.sqlite");
    seed_db(&db);

    let app = build_router(AppState::open(test_config(db, "127.0.0.1:8787", None)).expect("open"));

    // Invalid Host rejected on loopback (DNS rebinding guard).
    let bad_host = Request::builder()
        .uri("/api/v1/listens")
        .header(header::HOST, "evil.example:8787")
        .body(Body::empty())
        .expect("req");
    assert_eq!(
        app.clone().oneshot(bad_host).await.expect("r").status(),
        StatusCode::FORBIDDEN
    );

    // Mutating loopback request without Origin / Sec-Fetch-Site fails closed (403).
    let no_csrf = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/dedupe/preview")
        .header(header::HOST, "127.0.0.1:8787")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .expect("req");
    assert_eq!(
        app.clone().oneshot(no_csrf).await.expect("r").status(),
        StatusCode::FORBIDDEN
    );

    // Native GET /api/v1/exports?format=csv streams CSV.
    let exp_csv = Request::builder()
        .uri("/api/v1/exports?format=csv")
        .header(header::HOST, "127.0.0.1:8787")
        .body(Body::empty())
        .expect("req");
    let resp = app.clone().oneshot(exp_csv).await.expect("r");
    assert_eq!(resp.status(), StatusCode::OK);
    let csv_text = String::from_utf8(
        axum::body::to_bytes(resp.into_body(), 100_000)
            .await
            .expect("b")
            .to_vec(),
    )
    .expect("utf8");
    assert!(csv_text.contains("Radiohead"));
    assert!(csv_text.contains("Pink Floyd"));

    // Unknown /1/* returns ListenBrainz JSON 404.
    let lb_404 = app
        .clone()
        .oneshot(Request::get("/1/unknown").body(Body::empty()).expect("req"))
        .await
        .expect("r");
    assert_eq!(lb_404.status(), StatusCode::NOT_FOUND);
    let body = String::from_utf8(
        axum::body::to_bytes(lb_404.into_body(), 1024)
            .await
            .expect("b")
            .to_vec(),
    )
    .expect("utf8");
    assert!(body.contains("\"error\":\"Not found\""));
}
