#![forbid(unsafe_code)]

//! SQLite WAL persistence, schema migrations, and canonical deduplication transactions for ListenLog.

pub use listenlog_core::VERSION;

#[cfg(test)]
mod tests {
    #[test]
    fn sqlite_crate_links_core() {
        assert!(!super::VERSION.is_empty());
    }
}
