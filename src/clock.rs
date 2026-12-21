//! Wall-clock helpers shared across modules.

/// Current Unix time in whole seconds, or `None` if the system clock is
/// set before the Unix epoch.
#[cfg(not(target_arch = "wasm32"))]
pub fn try_now_epoch() -> Option<u64> {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

/// Browser build: `SystemTime::now()` panics on `wasm32-unknown-unknown`, so
/// read JavaScript's `Date.now()` through chrono's `wasmbind` feature.
#[cfg(target_arch = "wasm32")]
pub fn try_now_epoch() -> Option<u64> {
    u64::try_from(chrono::Utc::now().timestamp()).ok()
}

/// Current Unix time in whole seconds, or `0` if the system clock is set
/// before the Unix epoch.
pub fn now_epoch() -> u64 {
    try_now_epoch().unwrap_or(0)
}
