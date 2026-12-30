#![forbid(unsafe_code)]

//! Multi-ZIP discovery, source auto-detection, atomic archive writers, and remote API sync for ListenLog.

pub mod detect;
pub mod discover;
pub mod error;
pub mod export;

pub use detect::SourceHint;
pub use discover::{ParsedFileBatch, discover_input_files, parse_input_path};
pub use error::IoError;
pub use export::write_export_file;

#[cfg(test)]
mod tests;
