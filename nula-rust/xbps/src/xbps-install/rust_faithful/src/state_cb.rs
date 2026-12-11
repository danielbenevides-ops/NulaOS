//! State callback stubs for xbps-install
//!
//! These are placeholders for the state callback functionality
//! that would be used for progress reporting during transactions.

/// State callback type
pub type StateCb = Option<Box<dyn Fn(StateCbType, &str) + Send + Sync>>;

/// State callback types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateCbType {
    /// Transaction preparation started
    PrepStart,
    /// Transaction preparation progress
    PrepProgress,
    /// Transaction preparation finished
    PrepDone,
    /// Download started
    DownloadStart,
    /// Download progress
    DownloadProgress,
    /// Download finished
    DownloadDone,
    /// Install started
    InstallStart,
    /// Install progress
    InstallProgress,
    /// Install finished
    InstallDone,
    /// Configure started
    ConfigureStart,
    /// Configure progress
    ConfigureProgress,
    /// Configure finished
    ConfigureDone,
    /// Remove started
    RemoveStart,
    /// Remove progress
    RemoveProgress,
    /// Remove finished
    RemoveDone,
    /// Error occurred
    Error,
    /// Warning
    Warning,
}

/// Default no-op state callback
pub fn default_state_cb(_type: StateCbType, _msg: &str) {
    // No-op
}

/// Set global state callback
pub fn set_state_cb(_cb: StateCb) {
    // In a real implementation, this would store the callback globally
}