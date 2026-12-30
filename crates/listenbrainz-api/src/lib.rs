#![forbid(unsafe_code)]

//! Typed, rate-limit-aware Rust client for the **ListenBrainz API** (and compatible servers such as **Koito**).
//!
//! # Features
//! - `async` *(default)*: asynchronous [`Client`]
//! - `blocking`: synchronous [`blocking::Client`]
//! - `native-tls` *(default)* / `rustls`: TLS backend selection

#[cfg(feature = "blocking")]
pub mod blocking;
#[cfg(feature = "async")]
pub mod client;
pub mod error;
pub mod types;

#[cfg(feature = "async")]
pub use client::{Client, ClientBuilder};
pub use error::ListenBrainzError;
pub use types::{
    AdditionalInfo, DEFAULT_BASE_URL, Listen, ListenType, ListensPage, ListensRequest, MbidMapping,
    RetryConfig, SubmitListen, SubmitListensRequest, TrackMetadata, ValidateTokenResponse,
};

#[cfg(test)]
mod tests;
