use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use crate::types::{
    AdditionalInfo, ListenType, ListensRequest, RetryConfig, SubmitListen, SubmitListensRequest,
    TrackMetadata,
};

fn mock_server(
    responses: Vec<(&'static str, &'static str, &'static str)>,
) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let handle = thread::spawn(move || {
        for (status, headers, body) in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    (format!("http://{addr}"), handle)
}

#[cfg(feature = "async")]
#[tokio::test]
async fn async_client_fetches_listens_validates_token_and_submits() {
    let listens_body = r#"{"payload":{"listens":[{"listened_at":1700000500,"track_metadata":{"artist_name":"Radiohead","track_name":"Time","additional_info":{"duration":200}}}]}}"#;
    let valid_body = r#"{"code":200,"message":"Token valid.","valid":true,"user_name":"colin"}"#;
    let ok_body = r#"{"status":"ok"}"#;

    let (base_url, handle) = mock_server(vec![
        (
            "429 Too Many Requests",
            "Retry-After: 0\r\n",
            r#"{"code":429}"#,
        ),
        (
            "200 OK",
            "X-RateLimit-Remaining: 0\r\nX-RateLimit-Reset-In: 0\r\n",
            listens_body,
        ),
        ("200 OK", "", valid_body),
        ("200 OK", "", ok_body),
    ]);

    let client = crate::Client::builder()
        .base_url(base_url)
        .token("tok")
        .retry(RetryConfig {
            max_retries: 2,
            initial_backoff_ms: 5,
        })
        .build()
        .expect("build");

    let page = client
        .get_listens(&ListensRequest::new("colin"))
        .await
        .expect("listens");
    assert_eq!(page.listens.len(), 1);
    assert_eq!(page.listens[0].track_metadata.artist_name, "Radiohead");

    let valid = client.validate_token().await.expect("validate");
    assert!(valid.valid);
    assert_eq!(valid.user_name.as_deref(), Some("colin"));

    client
        .submit_listens(&SubmitListensRequest {
            listen_type: ListenType::Single,
            payload: vec![SubmitListen {
                listened_at: Some(1_700_000_600),
                track_metadata: TrackMetadata {
                    artist_name: "Pink Floyd".to_string(),
                    track_name: "Dogs".to_string(),
                    release_name: Some("Animals".to_string()),
                    additional_info: AdditionalInfo::default(),
                    mbid_mapping: Default::default(),
                },
            }],
        })
        .await
        .expect("submit");

    handle.join().expect("server");
}

#[cfg(feature = "blocking")]
#[test]
fn blocking_client_fetches_listens_cleanly() {
    let body = r#"{"payload":{"listens":[{"listened_at":1700000700,"track_metadata":{"artist_name":"Boards of Canada","track_name":"Roygbiv"}}]}}"#;
    let (base_url, handle) = mock_server(vec![("200 OK", "", body)]);

    let client = crate::blocking::Client::builder()
        .base_url(base_url)
        .build()
        .expect("build");

    let page = client
        .get_listens(&ListensRequest::new("colin"), None)
        .expect("listens");
    handle.join().expect("server");
    assert_eq!(page.listens.len(), 1);
    assert_eq!(page.listens[0].track_metadata.track_name, "Roygbiv");
}
