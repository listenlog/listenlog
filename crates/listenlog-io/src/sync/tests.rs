use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use listenlog_core::dto::SyncCredentialsUpdate;
use listenlog_core::{NoopProgressSink, SourceKind};

use super::{SyncCursor, SyncOptions, SyncService, run_sync};
use crate::credentials::{CredentialsStore, validate_koito_base_url};
use crate::error::IoError;

fn start_mock_server(
    responses: Vec<(&'static str, &'static str, &'static str)>,
) -> (String, Arc<AtomicUsize>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let addr = listener.local_addr().expect("local addr");
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hits);

    let handle = thread::spawn(move || {
        for (status, extra_headers, body) in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            hits_clone.fetch_add(1, Ordering::SeqCst);

            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{extra_headers}\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    (format!("http://{addr}"), hits, handle)
}

fn fast_opts() -> SyncOptions {
    SyncOptions {
        from_utc: None,
        full: false,
        max_retries: 3,
        initial_backoff_ms: 5,
        min_request_interval_ms: 0,
    }
}

#[tokio::test]
async fn lastfm_retries_http_200_error_29_and_resumes_after_interrupt() {
    let err29 = r#"{"error":29,"message":"Rate limit exceeded"}"#;
    let page1 = r##"{"recenttracks":{"track":[{"artist":{"#text":"Pink Floyd"},"album":{"#text":"Animals"},"name":"Dogs","date":{"uts":"1700000200"}}]}}"##;
    let page2 = r##"{"recenttracks":{"track":[{"artist":{"#text":"Pink Floyd"},"album":{"#text":"Animals"},"name":"Dogs","date":{"uts":"1700000200"}},{"artist":{"#text":"Radiohead"},"album":{"#text":"OK Computer"},"name":"Let Down","date":{"uts":"1700000100"}}]}}"##;
    let page3 = r##"{"recenttracks":{"track":[]}}"##;

    let (base_url, hits, handle) = start_mock_server(vec![
        ("200 OK", "", err29),
        ("200 OK", "", page1),
        ("200 OK", "", page2),
        ("200 OK", "", page3),
    ]);

    let service = SyncService::Lastfm {
        user: "tester".to_string(),
        api_key: "secret-key".to_string(),
        api_secret: None,
        session_key: None,
        base_url,
    };

    let interrupted = Arc::new(AtomicBool::new(false));
    let seen_hashes = Arc::new(std::sync::Mutex::new(HashSet::new()));
    let saved_cursor = Arc::new(std::sync::Mutex::new(SyncCursor::default()));

    let err = run_sync(
        &service,
        SyncCursor::default(),
        fast_opts(),
        &interrupted,
        &NoopProgressSink,
        |events, _, _, cursor| {
            let seen = Arc::clone(&seen_hashes);
            let cur_slot = Arc::clone(&saved_cursor);
            let intr = Arc::clone(&interrupted);
            async move {
                let mut inserted = 0u64;
                let mut guard = seen.lock().expect("seen");
                for ev in events {
                    if guard.insert(ev.source_event_hash) {
                        inserted += 1;
                    }
                }
                *cur_slot.lock().expect("cur") = cursor;
                intr.store(true, Ordering::SeqCst);
                Ok(inserted)
            }
        },
    )
    .await
    .expect_err("should stop on simulated interrupt");
    assert!(matches!(err, IoError::Interrupted));
    let resumed_cursor = saved_cursor.lock().expect("cur").clone();
    assert_eq!(resumed_cursor.backfill_to_ts_utc, Some(1_700_000_200));
    assert!(!resumed_cursor.backfill_complete);

    interrupted.store(false, Ordering::SeqCst);
    let report = run_sync(
        &service,
        resumed_cursor,
        fast_opts(),
        &interrupted,
        &NoopProgressSink,
        |events, _, _, cursor| {
            let seen = Arc::clone(&seen_hashes);
            async move {
                let mut inserted = 0u64;
                let mut guard = seen.lock().expect("seen");
                for ev in events {
                    if guard.insert(ev.source_event_hash) {
                        inserted += 1;
                    }
                }
                assert!(cursor.forward_cursor_ts_utc.is_some());
                Ok(inserted)
            }
        },
    )
    .await
    .expect("resume should finish cleanly");

    handle.join().expect("mock server");
    assert_eq!(hits.load(Ordering::SeqCst), 4);
    assert!(report.cursor.backfill_complete);
    assert_eq!(seen_hashes.lock().expect("seen").len(), 2);
}

#[tokio::test]
async fn listenbrainz_honors_ratelimit_headers_and_completes_backfill() {
    let page1 = r#"{"payload":{"listens":[{"listened_at":1700000500,"track_metadata":{"artist_name":"Radiohead","track_name":"Time","additional_info":{"duration":200}}}]}}"#;
    let empty = r#"{"payload":{"listens":[]}}"#;

    let (base_url, hits, handle) = start_mock_server(vec![
        (
            "429 Too Many Requests",
            "Retry-After: 0\r\n",
            r#"{"code":429}"#,
        ),
        (
            "200 OK",
            "X-RateLimit-Remaining: 0\r\nX-RateLimit-Reset-In: 0\r\n",
            page1,
        ),
        ("200 OK", "X-RateLimit-Remaining: 10\r\n", empty),
    ]);

    let service = SyncService::Koito {
        user: "colin".to_string(),
        token: Some("tok".to_string()),
        base_url,
    };

    let interrupted = AtomicBool::new(false);
    let total_events = Arc::new(AtomicUsize::new(0));

    let report = run_sync(
        &service,
        SyncCursor::default(),
        fast_opts(),
        &interrupted,
        &NoopProgressSink,
        |events, _, _, _| {
            let total = Arc::clone(&total_events);
            async move {
                let n = events.len();
                total.fetch_add(n, Ordering::SeqCst);
                Ok(n as u64)
            }
        },
    )
    .await
    .expect("koito sync");

    handle.join().expect("mock server");
    assert_eq!(hits.load(Ordering::SeqCst), 3);
    assert_eq!(total_events.load(Ordering::SeqCst), 1);
    assert!(report.cursor.backfill_complete);
    assert_eq!(report.cursor.forward_cursor_ts_utc, Some(1_700_000_500));
}

#[test]
fn credentials_store_enforces_koito_url_validation_and_partial_updates() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = CredentialsStore::for_db_path(&dir.path().join("listenlog.sqlite"));

    assert!(validate_koito_base_url("http://169.254.169.254/latest").is_err());
    assert!(validate_koito_base_url("http://[fe80::1]:8080").is_err());
    assert!(validate_koito_base_url("https://koito.lan:4110").is_ok());

    let bad_lb = SyncCredentialsUpdate {
        connection_id: None,
        source: SourceKind::Listenbrainz,
        label: None,
        account: Some("alice".into()),
        base_url: Some("https://evil.example".into()),
        api_key: None,
        api_secret: None,
        session_key: None,
        token: Some("tok".into()),
    };
    assert!(store.update(&bad_lb).is_err());

    let ok_koito = SyncCredentialsUpdate {
        connection_id: None,
        source: SourceKind::Koito,
        label: Some("Home".into()),
        account: Some("colin".into()),
        base_url: Some("https://koito.lan".into()),
        api_key: None,
        api_secret: None,
        session_key: None,
        token: Some("secret123".into()),
    };
    store.update(&ok_koito).expect("save koito");

    // Partial update preserves base_url and clears token with empty string.
    let clear_tok = SyncCredentialsUpdate {
        connection_id: None,
        source: SourceKind::Koito,
        label: None,
        account: None,
        base_url: None,
        api_key: None,
        api_secret: None,
        session_key: None,
        token: Some(String::new()),
    };
    store.update(&clear_tok).expect("clear token");
    let loaded = store.load_effective().expect("load");
    let koito = loaded
        .find_by_source(SourceKind::Koito)
        .expect("koito conn");
    assert_eq!(koito.base_url.as_deref(), Some("https://koito.lan"));
    assert!(koito.token.is_none());

    // Second Koito instance coexists independently and can be deleted cleanly.
    let second_koito = SyncCredentialsUpdate {
        connection_id: Some("koito-vps".into()),
        source: SourceKind::Koito,
        label: Some("VPS".into()),
        account: Some("colin".into()),
        base_url: Some("https://vps.example.com".into()),
        api_key: None,
        api_secret: None,
        session_key: None,
        token: Some("tok2".into()),
    };
    store.upsert_connection(&second_koito).expect("save vps");
    assert_eq!(
        store
            .load_effective()
            .expect("load2")
            .effective_connections()
            .len(),
        2
    );
    assert!(store.delete_connection("koito-vps").expect("delete vps"));
    assert_eq!(
        store
            .load_effective()
            .expect("load3")
            .effective_connections()
            .len(),
        1
    );
}
