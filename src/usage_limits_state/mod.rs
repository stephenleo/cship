//! Cross-process coordinator for OAuth usage data, shared per Claude config directory.
//!
//! Every `cship` invocation is a separate short-lived process; multiple
//! Claude Code sessions can invoke it at nearly the same time. This module
//! makes those processes share one on-disk state file and one fetch lock so
//! `/api/oauth/usage` is polled at most once per interval (60s by default,
//! user-configurable via `ttl`) per Claude config directory, regardless of how
//! many sessions or processes are running. A changed token gets one
//! additional, immediate fetch.
//!
//! This is the ONLY module that reads/writes the shared cross-process cache
//! directory (`platform::cship_shared_cache_dir()`). It does not make HTTP
//! calls itself — it drives `crate::usage_limits::fetch_usage_limits` and
//! persists its typed outcome.
//!
//! - `state`: the shared state file, its schema version, load and persist
//! - `lock`: the cross-process fetch lock and its attempt record
//! - `schedule`: fetch eligibility, backoff and outcome-driven transitions
//! - this file: the render-time entry points

mod lock;
mod schedule;
mod state;

pub(crate) use state::SharedUsageState;
// Only `cship explain` reads the state file directly, and it is native only.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use state::load_state_or_default;

use crate::usage_limits::UsageLimitsData;
use lock::{FetchLock, try_acquire_fetch_lock_in};
use schedule::{
    UNREADABLE_CREDENTIAL_GRACE_SECS, apply_fetch_outcome, effective_interval, fetch_may_be_needed,
    is_fresh_token_change, next_fetch_epoch,
};
use state::{load_state_from_dir, persist_state_to_dir};
use std::path::Path;
use std::time::Duration;

pub(crate) struct SharedUsageResolution {
    pub usage: Option<UsageLimitsData>,
}

/// Usage is only displayable when it was recorded under the fingerprint
/// currently in use — checked at read time, not
/// wiped destructively, so a stale value on disk simply never surfaces
/// under a different token rather than needing to be actively cleared.
pub(crate) fn displayable_usage(
    state: &SharedUsageState,
    fingerprint: &str,
) -> Option<UsageLimitsData> {
    if state.token_fingerprint.as_deref() == Some(fingerprint) {
        state.usage.clone()
    } else {
        None
    }
}

/// Render invocations must never stall waiting on the network — a slow or
/// unreachable API would otherwise block every eligible statusline render.
const RENDER_FETCH_TIMEOUT: Duration = Duration::from_secs(2);

/// Runs `fetch_fn` on a worker thread and waits up to `RENDER_FETCH_TIMEOUT`
/// for it to reply. The real fetch has its own, shorter client timeout, so
/// this wait is a backstop for a client that does not honor it. If the worker
/// has not replied in time its result is abandoned and this call reports
/// `NetworkError`, so the caller applies the same backoff as any other
/// transient failure instead of re-attempting on the very next render.
///
/// `lock` travels with the request. When the worker replies in time the lock
/// comes back with the outcome, so the caller can save the new state before
/// releasing it and no other process can fetch from the old state in between.
/// When the worker is abandoned it keeps the lock (`None` is returned) until
/// the request really ends, so no other process starts an overlapping one.
fn fetch_with_render_timeout<F>(
    fetch_fn: F,
    lock: FetchLock,
) -> (crate::usage_limits::UsageFetchOutcome, Option<FetchLock>)
where
    F: FnOnce() -> crate::usage_limits::UsageFetchOutcome + Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // If the receiver has given up, the unsent pair (and with it the
        // lock) is dropped here, once the request has ended.
        let _ = tx.send((fetch_fn(), lock));
    });
    match rx.recv_timeout(RENDER_FETCH_TIMEOUT) {
        Ok((outcome, lock)) => (outcome, Some(lock)),
        Err(_) => {
            tracing::warn!(
                "cship.usage_limits_state: API fetch timed out after {}s",
                RENDER_FETCH_TIMEOUT.as_secs()
            );
            (crate::usage_limits::UsageFetchOutcome::NetworkError, None)
        }
    }
}

/// Coordinator's single public entry point: resolve OAuth usage
/// data for the current token, fetching from the Anthropic API at most once
/// per the configured interval (60s default) across all concurrent `cship`
/// processes.
///
/// Non-blocking: a process that can't acquire the fetch lock renders
/// immediately from whatever's already on disk, never waits on another
/// process's in-flight fetch.
pub(crate) fn resolve_shared_usage(
    token: Option<&str>,
    configured_ttl: Option<u64>,
    now: u64,
) -> SharedUsageResolution {
    let dir = crate::platform::cship_shared_cache_dir();
    resolve_shared_usage_in(
        dir.as_deref(),
        |t: String| crate::usage_limits::fetch_usage_limits(&t),
        token,
        configured_ttl,
        now,
    )
}

/// `resolve_shared_usage` with the cache directory and the fetch function
/// injected, so the whole orchestration (eligibility, locking, token-change
/// probe, outcome handling, persistence) can be tested against a temp dir and
/// a fake fetch. With `dir = None` (no resolvable cache dir) nothing is read,
/// locked, fetched or persisted: without a shared directory there is no way to
/// keep concurrent processes from each fetching on every render.
fn resolve_shared_usage_in<F>(
    dir: Option<&Path>,
    fetch: F,
    token: Option<&str>,
    configured_ttl: Option<u64>,
    now: u64,
) -> SharedUsageResolution
where
    F: FnOnce(String) -> crate::usage_limits::UsageFetchOutcome + Send + 'static,
{
    let load = || match dir {
        Some(d) => load_state_from_dir(d),
        None => SharedUsageState::default_state(),
    };
    let Some(token) = token else {
        // The credential could not be read (the caller has logged why). A
        // keychain lookup can fail for a single render, so keep showing a
        // recent snapshot instead of blanking the API-only fields. Without a
        // token the snapshot cannot be matched to an account, so this stops
        // once it is older than the grace period (a real logout).
        let state = load();
        let recent =
            now.saturating_sub(state.usage_fetched_at_epoch) <= UNREADABLE_CREDENTIAL_GRACE_SECS;
        return SharedUsageResolution {
            usage: state.usage.filter(|_| recent),
        };
    };

    let fingerprint = crate::platform::token_fingerprint(token);
    let interval = effective_interval(configured_ttl);
    let state = load();
    let fresh_token_change = is_fresh_token_change(&state, &fingerprint);

    if !fresh_token_change && !fetch_may_be_needed(&state, &fingerprint, now) {
        return SharedUsageResolution {
            usage: displayable_usage(&state, &fingerprint),
        };
    }

    let Some(dir) = dir else {
        tracing::warn!(
            "cship.usage_limits_state: no Claude config directory could be resolved; usage API data will not refresh"
        );
        return SharedUsageResolution {
            usage: displayable_usage(&state, &fingerprint),
        };
    };
    let Some(lock) = try_acquire_fetch_lock_in(dir) else {
        return SharedUsageResolution {
            usage: displayable_usage(&state, &fingerprint),
        };
    };

    // Re-read: another process may have refreshed between the first read and
    // taking the lock.
    let mut state = load();
    let fresh_token_change = is_fresh_token_change(&state, &fingerprint);

    if lock.attempt_blocks(&fingerprint, interval, now)
        || (!fresh_token_change && !fetch_may_be_needed(&state, &fingerprint, now))
    {
        // Someone else already refreshed, or this fingerprint already spent
        // its one bypass probe and is now in normal backoff, or the state
        // file under-reports how recently a fetch ran because persisting it
        // is failing (see `FetchLock::attempt_blocks`). The lock-file check
        // applies even to a fresh token change: if persisting the probe's
        // outcome failed, the lock file is still what stops it from
        // re-firing on every render.
        return SharedUsageResolution {
            usage: displayable_usage(&state, &fingerprint),
        };
    }

    if fresh_token_change {
        // The old failure block no longer applies to this
        // token, the old schedule belonged to the old token, and any
        // existing rate-limit cooldown gets one probe rather than a blind
        // 15-minute wait — `apply_fetch_outcome` re-establishes backoff
        // normally below if the probe itself comes back 429. This bypass is
        // spent exactly once per newly-arrived fingerprint: if the probe
        // fails, `token_change_probe_fingerprint` records that below, so the
        // *next* render for this same fingerprint takes the
        // `fetch_may_be_needed` branch instead, like any ordinary render.
        //
        // `rate_limit_until_epoch` and `consecutive_errors` are cleared too:
        // they describe the *old* token's history. Left alone, a probe that
        // comes back NetworkError/InvalidResponse (rather than another 429)
        // would only bump `next_allowed_at_epoch`, leaving the old token's
        // rate-limit cooldown — up to `MAX_RATE_LIMIT_BACKOFF_SECS` — still
        // in effect and blocking the *new* token via `fetch_may_be_needed`'s
        // separate `rate_limit_until_epoch` check.
        state.failed_token_fingerprint = None;
        state.failed_token_retry_at_epoch = 0;
        state.next_allowed_at_epoch = now;
        state.rate_limit_until_epoch = 0;
        state.consecutive_errors = 0;
    }

    // Recorded before the request starts, with a provisional next fetch time,
    // so the attempt is on record even if this process is killed mid-request
    // or the request is abandoned at the render timeout.
    lock.record_attempt(&fingerprint, now.saturating_add(interval));

    let token_owned = token.to_string();
    let (outcome, lock) = fetch_with_render_timeout(move || fetch(token_owned), lock);
    let succeeded = matches!(outcome, crate::usage_limits::UsageFetchOutcome::Success(_));
    apply_fetch_outcome(&mut state, outcome, now, interval, &fingerprint);
    if succeeded {
        // Only a successful fetch commits the new fingerprint: this is the
        // moment the switch is actually recorded.
        state.token_fingerprint = Some(fingerprint.clone());
        state.token_change_probe_fingerprint = None;
    } else if fresh_token_change {
        // Spend this fingerprint's one out-of-schedule probe so subsequent
        // renders for the same still-uncommitted fingerprint respect normal
        // backoff instead of bypassing the schedule again.
        state.token_change_probe_fingerprint = Some(fingerprint.clone());
    }
    persist_state_to_dir(dir, &state);
    // Still under the lock (unless the request was abandoned): replace the
    // provisional record with the schedule the outcome produced, so the lock
    // file and the state file agree on when the next fetch is due.
    if let Some(lock) = &lock {
        lock.record_attempt(&fingerprint, next_fetch_epoch(&state, &fingerprint));
    }

    SharedUsageResolution {
        usage: displayable_usage(&state, &fingerprint),
    }
}

#[cfg(test)]
mod tests;
