use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use listenlog_core::NoopProgressSink;

use super::{SyncCursor, SyncOptions, SyncService, run_sync};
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

#[test]
fn lastfm_retries_http_200_error_29_and_resumes_after_interrupt() {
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
    let mut seen_hashes = HashSet::new();
    let mut saved_cursor = SyncCursor::default();

    // Run 1: retries error 29, commits page 1, then simulates Ctrl+C.
    let err = run_sync(
        &service,
        saved_cursor.clone(),
        fast_opts(),
        &interrupted,
        &NoopProgressSink,
        |events, _, _, cursor| {
            let mut inserted = 0u64;
            for ev in events {
                if seen_hashes.insert(ev.source_event_hash.clone()) {
                    inserted += 1;
                }
            }
            saved_cursor = cursor.clone();
            interrupted.store(true, Ordering::SeqCst);
            Ok(inserted)
        },
    )
    .expect_err("should stop on simulated interrupt");
    assert!(matches!(err, IoError::Interrupted));
    assert_eq!(saved_cursor.backfill_to_ts_utc, Some(1_700_000_200));
    assert!(!saved_cursor.backfill_complete);

    // Run 2: resumes cleanly from saved_cursor, deduplicating the 1s overlap play.
    interrupted.store(false, Ordering::SeqCst);
    let report = run_sync(
        &service,
        saved_cursor,
        fast_opts(),
        &interrupted,
        &NoopProgressSink,
        |events, _, _, cursor| {
            let mut inserted = 0u64;
            for ev in events {
                if seen_hashes.insert(ev.source_event_hash.clone()) {
                    inserted += 1;
                }
            }
            assert!(cursor.forward_cursor_ts_utc.is_some());
            Ok(inserted)
        },
    )
    .expect("resume should finish cleanly");

    handle.join().expect("mock server");
    assert_eq!(hits.load(Ordering::SeqCst), 4);
    assert!(report.cursor.backfill_complete);
    assert_eq!(seen_hashes.len(), 2);
}

#[test]
fn listenbrainz_honors_ratelimit_headers_and_completes_backfill() {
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
    let mut total_events = 0usize;

    let report = run_sync(
        &service,
        SyncCursor::default(),
        fast_opts(),
        &interrupted,
        &NoopProgressSink,
        |events, _, _, _| {
            total_events += events.len();
            Ok(events.len() as u64)
        },
    )
    .expect("koito sync");

    handle.join().expect("mock server");
    assert_eq!(hits.load(Ordering::SeqCst), 3);
    assert_eq!(total_events, 1);
    assert!(report.cursor.backfill_complete);
    assert_eq!(report.cursor.forward_cursor_ts_utc, Some(1_700_000_500));
}
