//! The shared on-disk state file: `SharedUsageState`, its schema version, and
//! loading and atomically persisting it in the shared cache directory.

use crate::usage_limits::UsageLimitsData;
use std::path::{Path, PathBuf};

// The filename's `-vN` suffix must be bumped in lockstep with
// `CURRENT_SCHEMA_VERSION` whenever the schema changes. Different-schema
// binaries then use separate files during a version rollout instead of
// endlessly overwriting each other's state (which would defeat the fetch
// throttle for the whole upgrade window). The compiler can't enforce this —
// keep the two in sync by hand.
const STATE_FILE_NAME: &str = "usage-limits-state-v3.json";
const CURRENT_SCHEMA_VERSION: u32 = 3;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct SharedUsageState {
    pub schema_version: u32,
    pub token_fingerprint: Option<String>,
    pub usage: Option<UsageLimitsData>,
    pub next_allowed_at_epoch: u64,
    pub rate_limit_until_epoch: u64,
    pub consecutive_errors: u32,
    pub failed_token_fingerprint: Option<String>,
    /// When the token in `failed_token_fingerprint` may be tried again. Kept
    /// apart from `next_allowed_at_epoch` so a rejected token's backoff does
    /// not delay a different token that shares this state.
    #[serde(default)]
    pub failed_token_retry_at_epoch: u64,
    /// Fingerprint of an as-yet-uncommitted (`token_fingerprint` still holds
    /// the previous token) token change that has already been given its one
    /// out-of-schedule "bypass and probe immediately" attempt. Additive
    /// field — `#[serde(default)]` so state files written before this field
    /// existed still deserialize (as `None`, i.e. "not yet probed").
    #[serde(default)]
    pub token_change_probe_fingerprint: Option<String>,
    /// When `usage` was last fetched successfully (0 = never). Bounds how long
    /// the snapshot is still shown while the credential cannot be read.
    #[serde(default)]
    pub usage_fetched_at_epoch: u64,
}

impl SharedUsageState {
    pub(super) fn default_state() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            token_fingerprint: None,
            usage: None,
            next_allowed_at_epoch: 0,
            rate_limit_until_epoch: 0,
            consecutive_errors: 0,
            failed_token_fingerprint: None,
            failed_token_retry_at_epoch: 0,
            token_change_probe_fingerprint: None,
            usage_fetched_at_epoch: 0,
        }
    }
}

pub(super) fn state_file_path_in(dir: &Path) -> PathBuf {
    dir.join(STATE_FILE_NAME)
}

pub(super) fn load_state_from_dir(dir: &Path) -> SharedUsageState {
    let path = state_file_path_in(dir);
    let raw = match std::fs::read_to_string(&path) {
        Ok(r) => r,
        // No state yet (first run, or the cache dir was cleared): normal.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return SharedUsageState::default_state();
        }
        Err(e) => {
            tracing::warn!(
                "cship.usage_limits_state: could not read {}: {e}",
                path.display()
            );
            return SharedUsageState::default_state();
        }
    };
    match serde_json::from_str::<SharedUsageState>(&raw) {
        Ok(state) if state.schema_version == CURRENT_SCHEMA_VERSION => state,
        Ok(state) => {
            tracing::warn!(
                "cship.usage_limits_state: schema version {} in {} is not {CURRENT_SCHEMA_VERSION}, ignoring it",
                state.schema_version,
                path.display()
            );
            SharedUsageState::default_state()
        }
        Err(e) => {
            tracing::warn!(
                "cship.usage_limits_state: invalid state JSON in {} ({e}), ignoring it",
                path.display()
            );
            SharedUsageState::default_state()
        }
    }
}

/// Atomically write `state` to `<dir>/{STATE_FILE_NAME}`: serialize,
/// write to a sibling temp file in the same directory, flush + fsync, then
/// rename over the target. `fs::rename` is atomic on both POSIX and NTFS
/// when source and destination are on the same volume (guaranteed here since
/// both live in `dir`), so a concurrent reader always sees either the
/// complete previous file or the complete new one, never a partial write.
pub(super) fn persist_state_to_dir(dir: &Path, state: &SharedUsageState) {
    if std::fs::create_dir_all(dir).is_err() {
        tracing::debug!("cship.usage_limits_state: could not create cache dir");
        return;
    }
    let json = match serde_json::to_string(state) {
        Ok(j) => j,
        Err(e) => {
            tracing::debug!("cship.usage_limits_state: failed to serialize state: {e}");
            return;
        }
    };
    let tmp_path = dir.join(format!("{STATE_FILE_NAME}.tmp.{}", std::process::id()));
    let write_result = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut f = private_open_options()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp_path)?;
        f.write_all(json.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_result {
        tracing::warn!("cship.usage_limits_state: failed to write temp state file: {e}");
        let _ = std::fs::remove_file(&tmp_path);
        return;
    }
    if let Err(e) = std::fs::rename(&tmp_path, state_file_path_in(dir)) {
        tracing::warn!("cship.usage_limits_state: failed to replace state file: {e}");
        let _ = std::fs::remove_file(&tmp_path);
    }
}

/// `OpenOptions` that create files owner-only (0600) on Unix, so the token
/// fingerprint stored in the state and lock files is never briefly readable by
/// other users. Windows relies on the current user's directory ACL; there is no
/// file-mode equivalent to set.
pub(super) fn private_open_options() -> std::fs::OpenOptions {
    #[allow(unused_mut)]
    let mut opts = std::fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts
}

pub(crate) fn load_state_or_default() -> SharedUsageState {
    match crate::platform::cship_shared_cache_dir() {
        Some(dir) => load_state_from_dir(&dir),
        None => SharedUsageState::default_state(),
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
