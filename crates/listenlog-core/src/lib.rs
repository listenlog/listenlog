#![forbid(unsafe_code)]

//! Pure domain logic, normalization, deduplication, streaming parsers, and serializers for ListenLog.
//!
//! This crate is strictly free of filesystem, network, async runtime, SQLite, ZIP, and CLI dependencies.

pub mod dedupe;
pub mod dto;
pub mod error;
pub mod exporters;
pub mod hash;
pub mod model;
pub mod normalize;
pub mod parsers;
pub mod progress;

/// Library version string matching Cargo package metadata.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use dedupe::{
    DedupeOutput, DedupeOverride, ListenSourceLink, MaterializedListen, OverrideAction, deduplicate,
};
pub use error::CoreError;
pub use hash::{HASH_VERSION_V1, HashInput, compute_source_event_hash};
pub use model::{DedupeConfig, ExportFormat, MatchReason, RawEvent, SourceKind};
pub use normalize::{NORMALIZATION_VERSION, normalize_key};
pub use progress::{NoopProgressSink, ProgressEvent, ProgressSink};
