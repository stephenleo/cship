//! Cross-process fetch lock: non-blocking OS-level advisory file lock.

use super::schedule::{MAX_RATE_LIMIT_BACKOFF_SECS, MIN_POLL_SPACING_SECS};
use super::state::private_open_options;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LOCK_FILE_NAME: &str = "usage-limits-fetch.lock";

/// Holds an OS-level advisory lock (`flock` on Unix, `LockFileEx` on
/// Windows) on the shared lock file for the duration of a fetch. Mutual
/// exclusion is kernel-enforced: only one process can hold the lock at a
/// time, and if the holder crashes or is killed the OS releases the lock
/// the moment its file descriptor closes — no staleness heuristic needed.
/// Dropping the `File` releases the lock; the lock file itself is left in
/// place (it's a permanent rendezvous point, not a token of ownership).
pub(super) struct FetchLock {
    _file: std::fs::File,
}

impl FetchLock {
    /// Records in the lock file itself that a fetch for `fingerprint` was
    /// attempted and that the next one is not due before `not_before_epoch`,
    /// independent of whether `persist_state_to_dir` succeeds. See
    /// `attempt_blocks` for why this matters.
    pub(super) fn record_attempt(&self, fingerprint: &str, not_before_epoch: u64) {
        use std::io::{Seek, Write};
        let mut f = &self._file;
        let record = format!("{fingerprint}\n{not_before_epoch}");
        let written = self
            ._file
            .set_len(0)
            .and_then(|()| f.rewind())
            .and_then(|()| f.write_all(record.as_bytes()));
        if let Err(e) = written {
            tracing::warn!("cship.usage_limits_state: could not record the fetch attempt: {e}");
        }
    }

    /// Backstop fetch-eligibility check, independent of `SharedUsageState`:
    /// true if this lock file records an attempt for `fingerprint` whose next
    /// allowed fetch time is still in the future.
    ///
    /// `persist_state_to_dir` can fail to durably record a completed fetch
    /// (read-only/unavailable cache dir, a rename blocked by an AV scanner or
    /// a sync client holding the target file open, ...). When that happens the
    /// state file under-reports how recently a fetch actually ran, so
    /// `fetch_may_be_needed` alone would judge every render eligible again and
    /// the API would be hit on every statusline render. `record_attempt`
    /// writes the lock file whenever a fetch starts and again once its outcome
    /// is known; a small in-place write is far more likely to survive whatever
    /// is blocking the state file's atomic rename.
    ///
    /// The record carries the scheduled next fetch time, not just "an attempt
    /// happened", so it agrees with the state file's schedule: a poll that
    /// `apply_fetch_outcome` scheduled sooner than `interval` (just after a
    /// window reset) is not blocked here, and a longer error backoff is kept.
    ///
    /// The fingerprint is part of the record so that (a) a freshly created,
    /// never-written lock file is not mistaken for an attempt, and (b)
    /// switching accounts is not throttled by the previous account's attempt.
    /// A time further ahead than any schedule this module produces (the clock
    /// was ahead when it was written, or the file is damaged) is ignored, so
    /// it cannot block fetching for longer than a real backoff would. Reads
    /// through the already-locked handle: on Windows a second handle cannot
    /// read a byte-range-locked file.
    pub(super) fn attempt_blocks(&self, fingerprint: &str, interval: u64, now: u64) -> bool {
        use std::io::{Read, Seek};
        let mut f = &self._file;
        let mut recorded = String::new();
        if f.rewind().is_err() || f.read_to_string(&mut recorded).is_err() {
            return false;
        }
        let Some((recorded_fingerprint, not_before)) = recorded.split_once('\n') else {
            return false;
        };
        if recorded_fingerprint != fingerprint {
            return false;
        }
        let Ok(not_before) = not_before.trim().parse::<u64>() else {
            return false;
        };
        now < not_before && not_before <= now.saturating_add(longest_scheduled_wait(interval))
    }
}

/// Upper bound on how far ahead of "now" this module ever schedules a fetch:
/// the longest error backoff or one regular interval, plus the spacing a
/// reset-aligned poll may add on top.
fn longest_scheduled_wait(interval: u64) -> u64 {
    interval
        .max(MAX_RATE_LIMIT_BACKOFF_SECS)
        .saturating_add(MIN_POLL_SPACING_SECS)
}

fn lock_path_in(dir: &Path) -> PathBuf {
    dir.join(LOCK_FILE_NAME)
}

/// How many times `try_acquire_fetch_lock_in` tries the lock before treating
/// it as held by another process, and how long it waits between tries.
const LOCK_ACQUIRE_ATTEMPTS: u32 = 5;
const LOCK_RETRY_DELAY: Duration = Duration::from_millis(2);

pub(super) fn try_acquire_fetch_lock_in(dir: &Path) -> Option<FetchLock> {
    if let Err(e) = std::fs::create_dir_all(dir) {
        tracing::warn!(
            "cship.usage_limits_state: could not create {}: {e}; usage API data will not refresh",
            dir.display()
        );
        return None;
    }
    let lock_path = lock_path_in(dir);
    let file = match private_open_options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
    {
        Ok(f) => f,
        Err(e) => {
            tracing::warn!(
                "cship.usage_limits_state: could not open {}: {e}; usage API data will not refresh",
                lock_path.display()
            );
            return None;
        }
    };
    // Non-blocking: if another process holds the lock, give up almost
    // immediately, since callers are a statusline renderer that must never
    // stall. A few short retries cover one case that is not real contention:
    // `flock` locks belong to the open file description, so a child process
    // forked by another thread (e.g. a `starship` passthrough) shares it
    // until that child execs, and a lock just released by this process can
    // look held for that moment. Worst case this adds about 10ms.
    let mut attempts_left = LOCK_ACQUIRE_ATTEMPTS;
    let locked = loop {
        attempts_left -= 1;
        match file.try_lock() {
            Err(std::fs::TryLockError::WouldBlock) if attempts_left > 0 => {
                std::thread::sleep(LOCK_RETRY_DELAY);
            }
            other => break other,
        }
    };
    match locked {
        Ok(()) => Some(FetchLock { _file: file }),
        // Another process is fetching: the normal contended case.
        Err(std::fs::TryLockError::WouldBlock) => None,
        Err(std::fs::TryLockError::Error(e)) => {
            tracing::warn!(
                "cship.usage_limits_state: could not lock {}: {e}; usage API data will not refresh",
                lock_path.display()
            );
            None
        }
    }
}

#[cfg(test)]
#[path = "lock_tests.rs"]
mod tests;
