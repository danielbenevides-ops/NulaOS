//! Fetch callback stubs for xbps-install
//!
//! These are placeholders for the fetch callback functionality
//! that would be used for progress reporting during downloads.

/// Fetch callback type
pub type FetchCb = Option<Box<dyn Fn(FetchCbType, &str, u64, u64) + Send + Sync>>;

/// Fetch callback types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchCbType {
    /// Download started
    Start,
    /// Download progress (current, total bytes)
    Progress,
    /// Download finished
    Done,
    /// Download error
    Error,
    /// Download skipped (already up to date)
    Skipped,
}

/// Default no-op fetch callback
pub fn default_fetch_cb(_type: FetchCbType, _file: &str, _current: u64, _total: u64) {
    // No-op
}

/// Set global fetch callback
pub fn set_fetch_cb(_cb: FetchCb) {
    // In a real implementation, this would store the callback globally
}