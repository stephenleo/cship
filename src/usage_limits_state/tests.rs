use super::schedule::{MIN_POLL_SPACING_SECS, UNAUTHORIZED_RETRY_SECS};
use super::state::state_file_path_in;
use super::*;
use crate::usage_limits::UsageLimitsData;

#[test]
fn test_fetch_with_render_timeout_returns_fast_outcome() {
    let dir = tempfile::tempdir().unwrap();
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    let (outcome, lock) = fetch_with_render_timeout(
        || crate::usage_limits::UsageFetchOutcome::Success(Box::default()),
        lock,
    );
    assert!(matches!(
        outcome,
        crate::usage_limits::UsageFetchOutcome::Success(_)
    ));
    // The lock comes back with the outcome, still held, so the caller can
    // save the new state before any other process may fetch.
    assert!(lock.is_some());
    assert!(try_acquire_fetch_lock_in(dir.path()).is_none());
    drop(lock);
    assert!(try_acquire_fetch_lock_in(dir.path()).is_some());
}

#[test]
fn test_fetch_with_render_timeout_abandons_slow_fetch() {
    let dir = tempfile::tempdir().unwrap();
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    let (outcome, lock) = fetch_with_render_timeout(
        || {
            std::thread::sleep(Duration::from_secs(5));
            crate::usage_limits::UsageFetchOutcome::Success(Box::default())
        },
        lock,
    );
    assert!(matches!(
        outcome,
        crate::usage_limits::UsageFetchOutcome::NetworkError
    ));
    assert!(lock.is_none(), "an abandoned request keeps the lock");
}

/// The OS lock must stay held (blocking a second `try_acquire_fetch_lock_in`)
/// until the background thread actually finishes, not just until the
/// render gives up waiting on it.
#[test]
fn test_fetch_with_render_timeout_keeps_lock_held_past_render_timeout() {
    let dir = tempfile::tempdir().unwrap();
    let lock = try_acquire_fetch_lock_in(dir.path()).unwrap();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (outcome, _) = fetch_with_render_timeout(
            || {
                // Longer than RENDER_FETCH_TIMEOUT (2s) but short enough
                // to keep the test fast.
                std::thread::sleep(RENDER_FETCH_TIMEOUT + Duration::from_millis(500));
                crate::usage_limits::UsageFetchOutcome::Success(Box::default())
            },
            lock,
        );
        let _ = done_tx.send(outcome);
    });

    // Wait past the render timeout — the caller above has already
    // "returned" its NetworkError outcome, but the real fetch (and thus
    // the lock) is still alive.
    std::thread::sleep(RENDER_FETCH_TIMEOUT + Duration::from_millis(100));
    assert!(
        try_acquire_fetch_lock_in(dir.path()).is_none(),
        "lock must still be held while the slow fetch is in flight"
    );

    // Let the slow fetch finish and release the lock. The lock drops
    // when the worker's unsent result is dropped, which can be a few
    // instructions after `done_rx` receives, so poll briefly instead of
    // racing a fixed sleep against that window.
    done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let reacquired = (0..50).find_map(|_| {
        let lock = try_acquire_fetch_lock_in(dir.path());
        if lock.is_none() {
            std::thread::sleep(Duration::from_millis(20));
        }
        lock
    });
    assert!(
        reacquired.is_some(),
        "lock must be released once the slow fetch actually completes"
    );
}

// ── resolve_shared_usage_in: the real orchestration, against a temp dir and a
// fake fetch (no network, no real credential, no global env) ──────────────

use crate::usage_limits::UsageFetchOutcome;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const OLD_TOKEN: &str = "old-token-aaaaaaaaaaaaaaaa";
const NEW_TOKEN: &str = "new-token-bbbbbbbbbbbbbbbb";
const TTL: u64 = 180;

/// Wall-clock now. The lock file's mtime is real, so the orchestration
/// tests must use real time (plus offsets), not an arbitrary epoch.
fn real_now() -> u64 {
    now_epoch_for_test()
}

pub(super) fn now_epoch_for_test() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// Runs one render against `dir` with a fake fetch returning `outcome`,
/// counting how many times the "network" was hit.
fn render_with(
    dir: &Path,
    calls: &Arc<AtomicUsize>,
    outcome: impl FnOnce() -> UsageFetchOutcome + Send + 'static,
    token: &str,
    now: u64,
) -> SharedUsageResolution {
    let calls = Arc::clone(calls);
    resolve_shared_usage_in(
        Some(dir),
        move |_token| {
            calls.fetch_add(1, Ordering::SeqCst);
            outcome()
        },
        Some(token),
        Some(TTL),
        now,
    )
}

pub(super) fn iso_at(epoch: u64) -> String {
    chrono::DateTime::from_timestamp(epoch as i64, 0)
        .unwrap()
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

fn success_with_pct(pct: f64) -> UsageFetchOutcome {
    UsageFetchOutcome::Success(Box::new(UsageLimitsData {
        five_hour_pct: pct,
        ..Default::default()
    }))
}

/// Seeds the state file as if `token` had been fetched successfully before.
fn seed_committed_state(dir: &Path, token: &str, now: u64) {
    let mut state = SharedUsageState::default_state();
    state.token_fingerprint = Some(crate::platform::token_fingerprint(token));
    state.next_allowed_at_epoch = now;
    state.usage_fetched_at_epoch = now;
    state.usage = Some(UsageLimitsData {
        five_hour_pct: 11.0,
        ..Default::default()
    });
    persist_state_to_dir(dir, &state);
}

#[test]
fn test_resolve_first_run_fetches_and_persists() {
    let dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let now = real_now();

    let r = render_with(
        dir.path(),
        &calls,
        || success_with_pct(42.0),
        NEW_TOKEN,
        now,
    );

    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "a fresh install must fetch"
    );
    assert_eq!(r.usage.unwrap().five_hour_pct, 42.0);
    let saved = load_state_from_dir(dir.path());
    assert_eq!(
        saved.token_fingerprint,
        Some(crate::platform::token_fingerprint(NEW_TOKEN))
    );
    assert_eq!(saved.usage.unwrap().five_hour_pct, 42.0);
}

#[test]
fn test_resolve_within_ttl_uses_saved_data_without_fetching() {
    let dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let now = real_now();
    render_with(
        dir.path(),
        &calls,
        || success_with_pct(42.0),
        NEW_TOKEN,
        now,
    );

    let r = render_with(
        dir.path(),
        &calls,
        || success_with_pct(99.0),
        NEW_TOKEN,
        now + 10,
    );

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(r.usage.unwrap().five_hour_pct, 42.0);
}

#[test]
fn test_resolve_after_ttl_fetches_again() {
    let dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let now = real_now();
    render_with(
        dir.path(),
        &calls,
        || success_with_pct(42.0),
        NEW_TOKEN,
        now,
    );

    let r = render_with(
        dir.path(),
        &calls,
        || success_with_pct(99.0),
        NEW_TOKEN,
        now + TTL + 1,
    );

    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(r.usage.unwrap().five_hour_pct, 99.0);
}

#[test]
fn test_resolve_without_token_never_fetches() {
    let dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&calls);
    let r = resolve_shared_usage_in(
        Some(dir.path()),
        move |_t| {
            c.fetch_add(1, Ordering::SeqCst);
            success_with_pct(1.0)
        },
        None,
        Some(TTL),
        real_now(),
    );
    assert!(r.usage.is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

/// One failed credential read (a keychain lookup that times out) must not
/// blank the API-only fields: the recent snapshot stays up, with no fetch.
#[test]
fn test_resolve_without_token_shows_recent_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let now = real_now();
    seed_committed_state(dir.path(), OLD_TOKEN, now);
    let calls = Arc::new(AtomicUsize::new(0));
    let render = |at: u64| {
        let c = Arc::clone(&calls);
        resolve_shared_usage_in(
            Some(dir.path()),
            move |_t| {
                c.fetch_add(1, Ordering::SeqCst);
                success_with_pct(1.0)
            },
            None,
            Some(TTL),
            at,
        )
    };

    let r = render(now + UNREADABLE_CREDENTIAL_GRACE_SECS);
    assert_eq!(r.usage.unwrap().five_hour_pct, 11.0);

    // Past the grace period it is a logout, not a blip: without a token
    // the snapshot cannot be tied to an account, so it is no longer shown.
    let r = render(now + UNREADABLE_CREDENTIAL_GRACE_SECS + 1);
    assert!(r.usage.is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

/// The poll scheduled just after a window reset must actually run, through
/// the whole entry point: the lock file's record of the previous attempt
/// carries the same schedule as the state file, so it does not hold the
/// early poll back for a full ttl.
#[test]
fn test_resolve_polls_just_after_window_reset_before_ttl() {
    let dir = tempfile::tempdir().unwrap();
    let now = real_now();
    let calls = Arc::new(AtomicUsize::new(0));
    let reset = iso_at(now + 20);

    render_with(
        dir.path(),
        &calls,
        move || {
            UsageFetchOutcome::Success(Box::new(UsageLimitsData {
                five_hour_pct: 90.0,
                five_hour_resets_at: reset,
                ..Default::default()
            }))
        },
        NEW_TOKEN,
        now,
    );
    let scheduled = load_state_from_dir(dir.path()).next_allowed_at_epoch;
    assert_eq!(scheduled, now + MIN_POLL_SPACING_SECS);

    let r = render_with(
        dir.path(),
        &calls,
        || success_with_pct(90.0),
        NEW_TOKEN,
        scheduled - 1,
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1, "not before the schedule");
    assert_eq!(r.usage.unwrap().five_hour_pct, 90.0);

    let r = render_with(
        dir.path(),
        &calls,
        || success_with_pct(2.0),
        NEW_TOKEN,
        scheduled,
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "the post-reset poll runs well inside ttl"
    );
    assert_eq!(r.usage.unwrap().five_hour_pct, 2.0);
}

/// An error backoff longer than ttl holds even when the state file cannot
/// be written: the lock file records the same schedule.
#[test]
fn test_resolve_unwritable_state_file_keeps_error_backoff_via_lock_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(state_file_path_in(dir.path())).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let now = real_now();
    let rate_limited = || UsageFetchOutcome::RateLimited {
        retry_after_seconds: Some(600),
    };

    render_with(dir.path(), &calls, rate_limited, NEW_TOKEN, now);
    render_with(dir.path(), &calls, rate_limited, NEW_TOKEN, now + TTL + 1);
    render_with(dir.path(), &calls, rate_limited, NEW_TOKEN, now + 599);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    render_with(dir.path(), &calls, rate_limited, NEW_TOKEN, now + 600);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

/// A cache dir that cannot be created means no lock and so no fetch, but
/// the render must still complete.
#[test]
fn test_resolve_uncreatable_cache_dir_never_fetches() {
    let tmp = tempfile::tempdir().unwrap();
    let blocker = tmp.path().join("not-a-dir");
    std::fs::write(&blocker, "").unwrap();
    let calls = Arc::new(AtomicUsize::new(0));

    let r = render_with(
        &blocker.join("cache"),
        &calls,
        || success_with_pct(1.0),
        NEW_TOKEN,
        real_now(),
    );
    assert!(r.usage.is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
fn test_resolve_without_cache_dir_never_touches_disk_or_locks() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&calls);
    let r = resolve_shared_usage_in(
        None,
        move |_t| {
            c.fetch_add(1, Ordering::SeqCst);
            success_with_pct(1.0)
        },
        Some(NEW_TOKEN),
        Some(TTL),
        real_now(),
    );
    // No cache dir means no lock can be taken, so no fetch is attempted.
    assert!(r.usage.is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

/// Another process holds the fetch lock: render from what's on disk and
/// never wait or fetch.
#[test]
fn test_resolve_when_lock_held_elsewhere_renders_saved_data_without_fetching() {
    let dir = tempfile::tempdir().unwrap();
    let now = real_now();
    seed_committed_state(dir.path(), NEW_TOKEN, now - 1);
    let _other_process = try_acquire_fetch_lock_in(dir.path()).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));

    let r = render_with(
        dir.path(),
        &calls,
        || success_with_pct(99.0),
        NEW_TOKEN,
        now,
    );

    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(r.usage.unwrap().five_hour_pct, 11.0);
}

/// The first render for a new token bypasses the old schedule and probes
/// once; if that fails, the second render must NOT probe again and must
/// respect the backoff the failure recorded.
#[test]
fn test_resolve_second_render_for_same_failing_new_token_does_not_bypass_again() {
    let dir = tempfile::tempdir().unwrap();
    let now = real_now();
    seed_committed_state(dir.path(), OLD_TOKEN, now);
    // The old token's schedule is far in the future; the switch bypasses it.
    let mut s = load_state_from_dir(dir.path());
    s.next_allowed_at_epoch = now + 9_999;
    persist_state_to_dir(dir.path(), &s);
    let calls = Arc::new(AtomicUsize::new(0));
    let rate_limited = || UsageFetchOutcome::RateLimited {
        retry_after_seconds: Some(400),
    };

    render_with(dir.path(), &calls, rate_limited, NEW_TOKEN, now);
    assert_eq!(calls.load(Ordering::SeqCst), 1, "first render probes once");
    let saved = load_state_from_dir(dir.path());
    assert_eq!(saved.rate_limit_until_epoch, now + 400);
    assert_ne!(
        saved.token_fingerprint,
        Some(crate::platform::token_fingerprint(NEW_TOKEN)),
        "a failed probe must never commit the new token"
    );

    render_with(dir.path(), &calls, rate_limited, NEW_TOKEN, now + 10);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "second render must respect the recorded backoff"
    );

    render_with(dir.path(), &calls, rate_limited, NEW_TOKEN, now + 401);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "normal scheduling resumes after the cooldown"
    );
}

/// A 401 on the new token blames it: it is retried only after the 401
/// backoff, while a different token fetches at once.
#[test]
fn test_resolve_unauthorized_new_token_backs_off_then_retries() {
    let dir = tempfile::tempdir().unwrap();
    let now = real_now();
    seed_committed_state(dir.path(), OLD_TOKEN, now);
    let calls = Arc::new(AtomicUsize::new(0));

    render_with(
        dir.path(),
        &calls,
        || UsageFetchOutcome::Unauthorized,
        NEW_TOKEN,
        now,
    );
    assert_eq!(
        load_state_from_dir(dir.path()).failed_token_fingerprint,
        Some(crate::platform::token_fingerprint(NEW_TOKEN))
    );

    render_with(
        dir.path(),
        &calls,
        || UsageFetchOutcome::Unauthorized,
        NEW_TOKEN,
        now + UNAUTHORIZED_RETRY_SECS - 1,
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "a rejected token is not retried inside its backoff"
    );

    // A different token is not blamed and fetches immediately.
    render_with(
        dir.path(),
        &calls,
        || success_with_pct(7.0),
        OLD_TOKEN,
        now + UNAUTHORIZED_RETRY_SECS - 1,
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

/// A 401 that was a passing server fault must not freeze the data until
/// the token next changes: the same token is retried after the backoff.
#[test]
fn test_resolve_unauthorized_same_token_recovers_after_backoff() {
    let dir = tempfile::tempdir().unwrap();
    let now = real_now();
    seed_committed_state(dir.path(), OLD_TOKEN, now);
    let calls = Arc::new(AtomicUsize::new(0));

    let r = render_with(
        dir.path(),
        &calls,
        || UsageFetchOutcome::Unauthorized,
        OLD_TOKEN,
        now,
    );
    assert_eq!(r.usage.unwrap().five_hour_pct, 11.0, "last data stays up");

    let r = render_with(
        dir.path(),
        &calls,
        || success_with_pct(42.0),
        OLD_TOKEN,
        now + UNAUTHORIZED_RETRY_SECS,
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(r.usage.unwrap().five_hour_pct, 42.0);
    assert_eq!(
        load_state_from_dir(dir.path()).failed_token_fingerprint,
        None
    );
}

/// A successful probe commits the new token and clears the probe marker.
#[test]
fn test_resolve_success_on_new_token_commits_fingerprint_and_clears_probe_marker() {
    let dir = tempfile::tempdir().unwrap();
    let now = real_now();
    seed_committed_state(dir.path(), OLD_TOKEN, now);
    let calls = Arc::new(AtomicUsize::new(0));

    let r = render_with(dir.path(), &calls, || success_with_pct(5.0), NEW_TOKEN, now);

    let saved = load_state_from_dir(dir.path());
    assert_eq!(
        saved.token_fingerprint,
        Some(crate::platform::token_fingerprint(NEW_TOKEN))
    );
    assert_eq!(saved.token_change_probe_fingerprint, None);
    assert_eq!(r.usage.unwrap().five_hour_pct, 5.0);
}

/// The old token's data must not be shown for the new token.
#[test]
fn test_resolve_does_not_show_previous_tokens_data_when_probe_fails() {
    let dir = tempfile::tempdir().unwrap();
    let now = real_now();
    seed_committed_state(dir.path(), OLD_TOKEN, now);
    let calls = Arc::new(AtomicUsize::new(0));

    let r = render_with(
        dir.path(),
        &calls,
        || UsageFetchOutcome::NetworkError,
        NEW_TOKEN,
        now,
    );

    assert!(r.usage.is_none());
}

/// A token switch must not inherit the old token's rate-limit cooldown,
/// even when the probe fails with a transient (non-429) error.
#[test]
fn test_resolve_token_switch_clears_inherited_rate_limit_on_transient_failure() {
    let dir = tempfile::tempdir().unwrap();
    let now = real_now();
    seed_committed_state(dir.path(), OLD_TOKEN, now);
    let mut s = load_state_from_dir(dir.path());
    s.rate_limit_until_epoch = now + 900;
    s.consecutive_errors = 3;
    persist_state_to_dir(dir.path(), &s);
    let calls = Arc::new(AtomicUsize::new(0));

    render_with(
        dir.path(),
        &calls,
        || UsageFetchOutcome::NetworkError,
        NEW_TOKEN,
        now,
    );

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let saved = load_state_from_dir(dir.path());
    assert_eq!(
        saved.rate_limit_until_epoch, 0,
        "the old token's cooldown must not survive the switch"
    );
    assert_eq!(saved.consecutive_errors, 1);
    // Eligible again once its own transient backoff elapses.
    render_with(
        dir.path(),
        &calls,
        || success_with_pct(3.0),
        NEW_TOKEN,
        now + TTL + 31,
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

/// The old token's 401 blame describes that token only; switching tokens
/// clears it, so it is not carried into the new token's state.
#[test]
fn test_resolve_token_switch_clears_old_tokens_401_blame() {
    let dir = tempfile::tempdir().unwrap();
    let now = real_now();
    seed_committed_state(dir.path(), OLD_TOKEN, now);
    let mut s = load_state_from_dir(dir.path());
    s.failed_token_fingerprint = Some(crate::platform::token_fingerprint(OLD_TOKEN));
    persist_state_to_dir(dir.path(), &s);
    let calls = Arc::new(AtomicUsize::new(0));

    render_with(
        dir.path(),
        &calls,
        || UsageFetchOutcome::NetworkError,
        NEW_TOKEN,
        now,
    );

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        load_state_from_dir(dir.path()).failed_token_fingerprint,
        None
    );
}

/// If the state file can never be written, the lock file's record of the
/// attempt must still stop a fetch on every render.
#[test]
fn test_resolve_unwritable_state_file_still_throttles_via_lock_file() {
    let dir = tempfile::tempdir().unwrap();
    // A directory where the state file should be makes every persist fail.
    std::fs::create_dir(state_file_path_in(dir.path())).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let now = real_now();

    render_with(dir.path(), &calls, || success_with_pct(1.0), NEW_TOKEN, now);
    render_with(
        dir.path(),
        &calls,
        || success_with_pct(1.0),
        NEW_TOKEN,
        now + 5,
    );
    render_with(
        dir.path(),
        &calls,
        || success_with_pct(1.0),
        NEW_TOKEN,
        now + 10,
    );

    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "persist failures must not turn into a fetch per render"
    );

    render_with(
        dir.path(),
        &calls,
        || success_with_pct(1.0),
        NEW_TOKEN,
        now + TTL + 1,
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "but ttl still re-opens fetching"
    );
}

#[test]
fn test_resolve_shared_usage_no_token_returns_no_usage() {
    let resolution = resolve_shared_usage(None, None, 1_000_000);
    assert!(resolution.usage.is_none());
}
