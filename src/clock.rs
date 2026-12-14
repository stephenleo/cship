//! Wall-clock helpers shared across modules.

use std::time::{SystemTime, UNIX_EPOCH};

/// Current Unix time in whole seconds, or `None` if the system clock is
/// set before the Unix epoch.
pub fn try_now_epoch() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

/// Current Unix time in whole seconds, or `0` if the system clock is set
/// before the Unix epoch.
pub fn now_epoch() -> u64 {
    try_now_epoch().unwrap_or(0)
}
