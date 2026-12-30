# lastfm-api

A typed, rate-limited Rust client for the **Last.fm API v2** supporting both `async` (default) and `blocking` workflows, built with `#![forbid(unsafe_code)]`.

## Highlights

- **Resilient backoff**: Automatically retries Last.fm's HTTP 200 JSON transient/rate-limit errors (`8`, `16`, `29`) and HTTP `429`/`5xx` with exponential backoff and configurable request pacing.
- **Private profile support**: Built-in desktop OAuth flow (`auth.getToken` → browser approval → `auth.getSession`) and automatic MD5 `api_sig` request signing.
- **Dual async + blocking**: `default = ["async", "native-tls"]`, with opt-in `blocking` and `rustls` features.
- **Typed endpoints**: `user.getRecentTracks` (timestamp-bounded pagination), `user.getInfo`, `auth.getToken`, and `auth.getSession`.

## Feature Flags

| Feature | Default | Description |
| --- | :---: | --- |
| `async` | yes | Asynchronous `lastfm_api::Client` |
| `blocking` | no | Synchronous `lastfm_api::blocking::Client` |
| `native-tls` | yes | Platform native TLS via `reqwest/native-tls` |
| `rustls` | no | Pure-Rust TLS via `reqwest/rustls` |

## Example (Async)

```rust,no_run
use lastfm_api::{Client, RecentTracksRequest};

# async fn example() -> Result<(), lastfm_api::LastfmError> {
let client = Client::builder("YOUR_API_KEY").build()?;
let page = client
    .get_recent_tracks(&RecentTracksRequest::new("rj").limit(50))
    .await?;
println!("Fetched {} tracks", page.tracks.len());
# Ok(())
# }
```

## License

Dual-licensed under `MIT OR Apache-2.0`.
