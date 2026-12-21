use super::*;
use crate::usage_limits_state::schedule::{fetch_may_be_needed, is_fresh_token_change};
use crate::usage_limits_state::state::{
    SharedUsageState, persist_state_to_dir, state_file_path_in,
};
use crate::usage_limits_state::tests::now_epoch_for_test;

#[test]
fn test_lock_first_process_acquires() {
    let dir = tempfile::tempdir().unwrap();
    let lock = try_acquire_fetch_lock_in(dir.path());
    assert!(lock.is_some());
}

#[test]
fn test_lock_concurrent_acquire_while_held_fails_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let _first = try_acquire_fetch_lock_in(dir.path()).unwrap();
    let second = try_acquire_fetch_lock_in(dir.path());
    assert!(second.is_none());
}

#[test]
fn test_lock_released_on_drop_can_be_immediately_reacquired() {
    let dir = tempfile::tempdir().unwrap();
    {
        let _lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    } // dropped here — OS releases the advisory lock
    let second = try_acquire_fetch_lock_in(dir.path());
    assert!(second.is_some());
}

/// A pre-existing lock *file* with no live lock on it (e.g. left behind
/// by a previous run — the file is a permanent rendezvous point, never
/// deleted) must not block acquisition: only a held OS lock blocks.
#[test]
fn test_lock_preexisting_unlocked_file_does_not_block() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(LOCK_FILE_NAME), "leftover").unwrap();
    let lock = try_acquire_fetch_lock_in(dir.path());
    assert!(lock.is_some());
}

/// Crash recovery: if the holding process dies without running our
/// `Drop` (simulated by dropping the raw locked `File` directly, never
/// constructing a `FetchLock`), the OS releases the lock as soon as the
/// descriptor closes — a new acquire succeeds with no staleness wait.
#[test]
fn test_lock_released_by_os_when_holder_crashes() {
    let dir = tempfile::tempdir().unwrap();
    let lock_path = dir.path().join(LOCK_FILE_NAME);
    let crashed_holder = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .unwrap();
    crashed_holder.try_lock().unwrap();

    // While "crashed_holder" is alive and holding the lock, acquisition
    // must fail...
    assert!(try_acquire_fetch_lock_in(dir.path()).is_none());

    // ...and the moment its handle closes, the OS releases the lock.
    drop(crashed_holder);
    assert!(try_acquire_fetch_lock_in(dir.path()).is_some());
}

#[test]
fn test_attempt_blocks_until_recorded_time() {
    let dir = tempfile::tempdir().unwrap();
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    let now = 2_000_000;
    lock.record_attempt("fp-1", now + 60);
    assert!(lock.attempt_blocks("fp-1", 60, now));
    assert!(lock.attempt_blocks("fp-1", 60, now + 59));
    assert!(!lock.attempt_blocks("fp-1", 60, now + 60));
}

/// The record survives the lock being released and taken by another
/// process, and a later record replaces an earlier, longer one.
#[test]
fn test_attempt_record_persists_and_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let now = 2_000_000;
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    lock.record_attempt("fp-1", now + 600);
    lock.record_attempt("fp-1", now + 30);
    drop(lock);

    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    assert!(lock.attempt_blocks("fp-1", 600, now + 29));
    assert!(!lock.attempt_blocks("fp-1", 600, now + 30));
}

/// A freshly created lock file records no attempt. It must not be
/// mistaken for "a fetch just ran", or the very first render (or the
/// first after the cache dir is wiped) would skip fetching.
#[test]
fn test_attempt_blocks_false_for_fresh_lock_file() {
    let dir = tempfile::tempdir().unwrap();
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    assert!(!lock.attempt_blocks("fp-1", 60, now_epoch_for_test()));
}

/// A lock file that does not hold a well-formed record never blocks.
#[test]
fn test_attempt_blocks_false_for_malformed_record() {
    let dir = tempfile::tempdir().unwrap();
    for content in ["fp-1", "fp-1\n", "fp-1\nsoon", "\n2000060"] {
        std::fs::write(lock_path_in(dir.path()), content).unwrap();
        let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
        assert!(!lock.attempt_blocks("fp-1", 60, 2_000_000), "{content:?}");
    }
}

/// A record further ahead than any schedule this module produces (written
/// while the clock was ahead, or damaged) must not block fetching.
#[test]
fn test_attempt_blocks_ignores_implausibly_distant_record() {
    let dir = tempfile::tempdir().unwrap();
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    let now = 2_000_000;
    let longest = longest_scheduled_wait(60);
    lock.record_attempt("fp-1", now + longest);
    assert!(lock.attempt_blocks("fp-1", 60, now));
    lock.record_attempt("fp-1", now + longest + 1);
    assert!(!lock.attempt_blocks("fp-1", 60, now));
    lock.record_attempt("fp-1", u64::MAX);
    assert!(!lock.attempt_blocks("fp-1", 60, now));
}

/// Persist-failure amplification: even though `state.next_allowed_at_epoch`
/// never advances (simulating a cache dir where persisting fails), a
/// second render before the recorded time must not be judged eligible,
/// because the lock file records the attempt.
#[test]
fn test_attempt_blocks_reeligibility_despite_stale_state() {
    let dir = tempfile::tempdir().unwrap();
    let now = now_epoch_for_test();
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    lock.record_attempt("fp-1", now + 60);
    drop(lock);

    let state = SharedUsageState::default_state(); // next_allowed_at_epoch stuck at 0
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();

    assert!(fetch_may_be_needed(&state, "fp-1", now)); // state alone says "go"
    assert!(lock.attempt_blocks("fp-1", 60, now)); // backstop says "no"
}

/// Same amplification for the fresh-token-change bypass: if persisting the
/// probe's outcome fails, the fingerprint stays "fresh" on every render,
/// so the lock's record of the attempt must still gate it.
#[test]
fn test_attempt_blocks_fresh_token_bypass_despite_stale_state() {
    let dir = tempfile::tempdir().unwrap();
    let now = now_epoch_for_test();
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    lock.record_attempt("fp-new", now + 60);
    drop(lock);

    let state = SharedUsageState::default_state();
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();

    assert!(is_fresh_token_change(&state, "fp-new")); // state alone says "bypass"
    assert!(lock.attempt_blocks("fp-new", 60, now));
}

/// Switching accounts right after a fetch must not be throttled by the
/// previous account's attempt: the new token gets its one probe.
#[test]
fn test_attempt_blocks_false_for_different_token() {
    let dir = tempfile::tempdir().unwrap();
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    let now = 2_000_000;
    lock.record_attempt("fp-old", now + 60);
    assert!(!lock.attempt_blocks("fp-new", 60, now));
}

/// The state and lock files hold a token fingerprint, so they must be
/// owner-only from creation (not chmod'd afterwards).
#[cfg(unix)]
#[test]
fn test_state_and_lock_files_are_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    persist_state_to_dir(dir.path(), &SharedUsageState::default_state());
    for path in [lock_path_in(dir.path()), state_file_path_in(dir.path())] {
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{}", path.display());
    }
    drop(lock);
}
