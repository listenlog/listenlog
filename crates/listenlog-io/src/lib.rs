#![forbid(unsafe_code)]

//! Multi-ZIP discovery, source auto-detection, atomic archive writers, and remote API sync for ListenLog.

pub use listenlog_core::VERSION;

#[cfg(test)]
mod tests {
    #[test]
    fn io_crate_links_core() {
        assert!(!super::VERSION.is_empty());
    }
}
