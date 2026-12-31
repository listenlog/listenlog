use std::net::SocketAddr;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use listenlog_core::dto::{
    JobAccepted, JobStatus, JobStatusResponse, ListensPage, SyncStatusEntry,
};
use tower::ServiceExt;

use crate::{AppState, ServerConfig, build_router};

fn scrobble_config(db_path: std::path::PathBuf) -> ServerConfig {
    ServerConfig {
        db_path,
        bind: "127.0.0.1:8787".parse::<SocketAddr>().expect("addr"),
        enable_scrobble_api: true,
        scrobble_dedupe_debounce_secs: 1,
        no_ui: true,
        cors_origin: None,
        trust_proxy: false,
        max_upload_mb: 16,
        unsafe_no_auth: false,
        api_token: None,
        scrobble_token: Some("scrobble-secret".to_string()),
        scrobble_user: "colin".to_string(),
    }
}

#[tokio::test]
async fn multipart_import_job_and_sync_credentials_work() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = AppState::open(scrobble_config(dir.path().join("imp.sqlite"))).expect("open");
    let app = build_router(state);

    let boundary = "----LLBound";
    let csv = "artist,album,track,date\nRadiohead,In Rainbows,Nude,01 Mar 2024 14:00\n";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"files[]\"; filename=\"lfm.csv\"\r\nContent-Type: text/csv\r\n\r\n{csv}\r\n--{boundary}--\r\n"
    );

    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/imports")
        .header(header::HOST, "127.0.0.1:8787")
        .header("sec-fetch-site", "same-origin")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .expect("req");
    let resp = app.clone().oneshot(req).await.expect("resp");
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let accepted: JobAccepted = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), 4096)
            .await
            .expect("b"),
    )
    .expect("json");

    // Wait briefly for background import + dedupe job to complete.
    let mut final_status = JobStatus::Running;
    for _ in 0..30 {
        let poll = Request::builder()
            .uri(format!("/api/v1/jobs/{}", accepted.job_id))
            .header(header::HOST, "127.0.0.1:8787")
            .body(Body::empty())
            .expect("req");
        let r = app.clone().oneshot(poll).await.expect("r");
        let snap: JobStatusResponse =
            serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 4096).await.expect("b"))
                .expect("json");
        final_status = snap.status;
        if final_status != JobStatus::Running {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(final_status, JobStatus::Completed);

    // Uploaded file is retained in <db_dir>/uploads/ and re-downloadable.
    let files_req = Request::builder()
        .uri("/api/v1/imports/files")
        .header(header::HOST, "127.0.0.1:8787")
        .body(Body::empty())
        .expect("req");
    let files_resp = app.clone().oneshot(files_req).await.expect("r");
    let files: Vec<String> = serde_json::from_slice(
        &axum::body::to_bytes(files_resp.into_body(), 4096)
            .await
            .expect("b"),
    )
    .expect("json");
    assert_eq!(files, vec!["lfm.csv".to_string()]);

    let dl_req = Request::builder()
        .uri("/api/v1/imports/files/lfm.csv")
        .header(header::HOST, "127.0.0.1:8787")
        .body(Body::empty())
        .expect("req");
    let dl_resp = app.clone().oneshot(dl_req).await.expect("r");
    assert_eq!(dl_resp.status(), StatusCode::OK);
    let dl_bytes = axum::body::to_bytes(dl_resp.into_body(), 4096)
        .await
        .expect("b");
    assert_eq!(dl_bytes.as_ref(), csv.as_bytes());

    // Save Koito credentials via write-only PUT and confirm status omits raw token.
    let put_cred = Request::builder()
        .method(Method::PUT)
        .uri("/api/v1/sync/credentials")
        .header(header::HOST, "127.0.0.1:8787")
        .header("sec-fetch-site", "same-origin")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            r#"{"source":"koito","account":"colin","base_url":"https://koito.lan","token":"supersecret"}"#,
        ))
        .expect("req");
    assert_eq!(
        app.clone().oneshot(put_cred).await.expect("r").status(),
        StatusCode::NO_CONTENT
    );

    let status_req = Request::builder()
        .uri("/api/v1/sync/status")
        .header(header::HOST, "127.0.0.1:8787")
        .body(Body::empty())
        .expect("req");
    let status_resp = app.clone().oneshot(status_req).await.expect("r");
    let raw_bytes = axum::body::to_bytes(status_resp.into_body(), 10_000)
        .await
        .expect("b");
    let raw_text = String::from_utf8(raw_bytes.to_vec()).expect("utf8");
    assert!(!raw_text.contains("supersecret"));
    let entries: Vec<SyncStatusEntry> = serde_json::from_str(&raw_text).expect("json");
    let koito = entries
        .iter()
        .find(|e| e.source == listenlog_core::SourceKind::Koito)
        .expect("koito");
    assert!(koito.configured);
    assert_eq!(koito.base_url.as_deref(), Some("https://koito.lan"));
}

#[tokio::test]
async fn live_scrobble_validate_playing_now_and_debounced_dedupe_work() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = AppState::open(scrobble_config(dir.path().join("scrobble.sqlite"))).expect("open");
    let app = build_router(state.clone());

    // Validate token (valid & invalid).
    let ok_tok = Request::builder()
        .uri("/1/validate-token")
        .header(header::AUTHORIZATION, "Token scrobble-secret")
        .body(Body::empty())
        .expect("req");
    let r = app.clone().oneshot(ok_tok).await.expect("r");
    assert_eq!(r.status(), StatusCode::OK);
    let body = String::from_utf8(
        axum::body::to_bytes(r.into_body(), 1024)
            .await
            .expect("b")
            .to_vec(),
    )
    .expect("utf8");
    assert!(body.contains("\"valid\":true"));
    assert!(body.contains("\"user_name\":\"colin\""));

    // playing_now stores ephemeral state (not written to DB).
    let np_req = Request::builder()
        .method(Method::POST)
        .uri("/1/submit-listens")
        .header(header::AUTHORIZATION, "Token scrobble-secret")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            r#"{"listen_type":"playing_now","payload":[{"track_metadata":{"artist_name":"Daft Punk","track_name":"Aerodynamic"}}]}"#,
        ))
        .expect("req");
    assert_eq!(
        app.clone().oneshot(np_req).await.expect("r").status(),
        StatusCode::OK
    );
    assert_eq!(
        state.current_now_playing().expect("np").track,
        "Aerodynamic"
    );

    // single scrobble persists to raw_events and marks deduper dirty.
    let single_req = Request::builder()
        .method(Method::POST)
        .uri("/1/submit-listens")
        .header(header::AUTHORIZATION, "Token scrobble-secret")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            r#"{"listen_type":"single","payload":[{"listened_at":1710000000,"track_metadata":{"artist_name":"Daft Punk","track_name":"Aerodynamic","release_name":"Discovery"}}]}"#,
        ))
        .expect("req");
    assert_eq!(
        app.clone().oneshot(single_req).await.expect("r").status(),
        StatusCode::OK
    );

    // Flush debounced dedupe and verify listen materialized.
    state.deduper.flush_if_dirty(&state).await;
    let listens_req = Request::builder()
        .uri("/api/v1/listens")
        .header(header::HOST, "127.0.0.1:8787")
        .body(Body::empty())
        .expect("req");
    let resp = app.clone().oneshot(listens_req).await.expect("r");
    let page: ListensPage = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), 10_000)
            .await
            .expect("b"),
    )
    .expect("json");
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].listen.track, "Aerodynamic");
}
