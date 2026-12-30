use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use crate::auth::{authorize_url, compute_api_sig};
use crate::types::{RecentTracksRequest, RetryConfig};

fn mock_server(responses: Vec<(&'static str, &'static str)>) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let handle = thread::spawn(move || {
        for (status, body) in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    (format!("http://{addr}"), handle)
}

#[test]
fn api_sig_excludes_format_and_is_32_hex_chars() {
    let p1 = vec![
        ("method", "auth.getToken".to_string()),
        ("format", "json".to_string()),
        ("api_key", "key".to_string()),
    ];
    let p2 = vec![
        ("api_key", "key".to_string()),
        ("method", "auth.getToken".to_string()),
    ];
    let sig = compute_api_sig(&p1, "secret");
    assert_eq!(sig.len(), 32);
    assert_eq!(sig, compute_api_sig(&p2, "secret"));
    assert!(authorize_url("key", "tok").contains("token=tok"));
}

#[cfg(feature = "async")]
#[tokio::test]
async fn async_client_retries_error_29_and_parses_recent_tracks() {
    let err29 = r#"{"error":29,"message":"Rate limit exceeded"}"#;
    let ok = r##"{"recenttracks":{"track":[{"artist":{"#text":"Pink Floyd"},"album":{"#text":"Animals"},"name":"Dogs","date":{"uts":"1700000200"}}],"@attr":{"page":"1","totalPages":"1","total":"1"}}}"##;
    let (base_url, handle) = mock_server(vec![("200 OK", err29), ("200 OK", ok)]);

    let client = crate::Client::builder("key")
        .api_secret("secret")
        .session_key("sk")
        .base_url(base_url)
        .retry(RetryConfig {
            max_retries: 2,
            initial_backoff_ms: 5,
            min_request_interval_ms: 0,
        })
        .build()
        .expect("build");

    let page = client
        .get_recent_tracks(&RecentTracksRequest::new("tester"))
        .await
        .expect("fetch");
    handle.join().expect("server");
    assert_eq!(page.tracks.len(), 1);
    assert_eq!(page.tracks[0].artist, "Pink Floyd");
    assert_eq!(page.tracks[0].timestamp_utc, Some(1_700_000_200));
}

#[cfg(feature = "blocking")]
#[test]
fn blocking_client_auth_and_user_info_work() {
    let tok = r#"{"token":"tok123"}"#;
    let sess = r#"{"session":{"name":"tester","key":"sk999","subscriber":1}}"#;
    let info =
        r#"{"user":{"name":"tester","playcount":"42000","registered":{"unixtime":"1300000000"}}}"#;
    let (base_url, handle) = mock_server(vec![("200 OK", tok), ("200 OK", sess), ("200 OK", info)]);

    let client = crate::blocking::Client::builder("key")
        .api_secret("secret")
        .base_url(base_url)
        .retry(RetryConfig {
            max_retries: 1,
            initial_backoff_ms: 5,
            min_request_interval_ms: 0,
        })
        .build()
        .expect("build");

    let t = client.auth_get_token().expect("token");
    assert_eq!(t, "tok123");
    let s = client.auth_get_session(&t).expect("session");
    assert_eq!(s.key, "sk999");
    assert!(s.subscriber);
    let u = client.get_user_info("tester").expect("info");
    assert_eq!(u.playcount, 42_000);
    handle.join().expect("server");
}
