#![forbid(unsafe_code)]

//! Pure domain logic, normalization, deduplication, streaming parsers, and serializers for ListenLog.
//!
//! This crate is strictly free of filesystem, network, async runtime, SQLite, ZIP, and CLI dependencies.

/// Library version string matching Cargo package metadata.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn version_is_non_empty() {
        assert!(!VERSION.is_empty());
    }
}
