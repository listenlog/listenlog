#![forbid(unsafe_code)]

//! Typed, rate-limited Rust client for the **Last.fm API v2** (`async` and `blocking`).
//!
//! # Features
//! - `async` *(default)*: asynchronous [`Client`]
//! - `blocking`: synchronous [`blocking::Client`]
//! - `native-tls` *(default)* / `rustls`: TLS backend selection

pub mod auth;
#[cfg(feature = "blocking")]
pub mod blocking;
#[cfg(feature = "async")]
pub mod client;
pub mod error;
pub mod types;

pub use auth::{Session, authorize_url, compute_api_sig};
#[cfg(feature = "async")]
pub use client::{Client, ClientBuilder};
pub use error::LastfmError;
pub use types::{
    DEFAULT_BASE_URL, RecentTrack, RecentTracksPage, RecentTracksRequest, RetryConfig, UserInfo,
};

#[cfg(test)]
mod tests;
