# listenbrainz-api

A typed, rate-limit-aware Rust client for the **ListenBrainz API** (and compatible self-hosted scrobblers such as **Koito** via custom `base_url`), supporting both `async` (default) and `blocking` workflows with `#![forbid(unsafe_code)]`.

## Highlights

- **Dynamic rate-limit throttling**: Honors `X-RateLimit-Remaining`, `X-RateLimit-Reset-In`, and `Retry-After` headers automatically, plus exponential backoff on `429` / `5xx`.
- **ListenBrainz & Koito compatible**: Point `.base_url(...)` at any ListenBrainz-compatible server.
- **Dual async + blocking**: `default = ["async", "native-tls"]`, with opt-in `blocking` and `rustls` features.
- **Typed endpoints**: `GET /1/user/{user}/listens`, `GET /1/validate-token`, and `POST /1/submit-listens` (`single`, `playing_now`, `import`).

## Example (Async)

```rust,no_run
use listenbrainz_api::{Client, ListensRequest};

# async fn example() -> Result<(), listenbrainz_api::ListenBrainzError> {
let client = Client::builder().token("YOUR_USER_TOKEN").build()?;
let page = client
    .get_listens(&ListensRequest::new("yourname").count(100))
    .await?;
println!("Fetched {} listens", page.listens.len());
# Ok(())
# }
```

## License

Dual-licensed under `MIT OR Apache-2.0`.
