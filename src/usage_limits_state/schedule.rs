//! Fetch eligibility, backoff, and outcome-driven state transitions.

use super::state::SharedUsageState;
use crate::usage_limits::UsageLimitsData;

const DEFAULT_API_INTERVAL_SECS: u64 = 60;
pub(super) const MAX_RATE_LIMIT_BACKOFF_SECS: u64 = 900;
const TRANSIENT_ERROR_RETRY_SECS: u64 = 30;
/// How long to wait before retrying a token the API rejected with a 401.
pub(super) const UNAUTHORIZED_RETRY_SECS: u64 = MAX_RATE_LIMIT_BACKOFF_SECS;
/// How long the last snapshot is still shown while the credential cannot be read.
pub(super) const UNREADABLE_CREDENTIAL_GRACE_SECS: u64 = MAX_RATE_LIMIT_BACKOFF_SECS;
/// Poll this long after a known window reset, so the API has rolled the window over.
const RESET_CONFIRMATION_BUFFER_SECS: u64 = 5;
/// Two polls are never scheduled closer together than this (or `ttl`, if shorter).
pub(super) const MIN_POLL_SPACING_SECS: u64 = 30;

pub(super) fn fetch_may_be_needed(state: &SharedUsageState, fingerprint: &str, now: u64) -> bool {
    now >= next_fetch_epoch(state, fingerprint)
}

/// Earliest time a fetch for `fingerprint` is due under `state`'s schedule.
pub(super) fn next_fetch_epoch(state: &SharedUsageState, fingerprint: &str) -> u64 {
    let schedule = state
        .next_allowed_at_epoch
        .max(state.rate_limit_until_epoch);
    if state.failed_token_fingerprint.as_deref() == Some(fingerprint) {
        schedule.max(state.failed_token_retry_at_epoch)
    } else {
        schedule
    }
}

/// A token change is "fresh" — eligible for the one-time bypass-and-probe
/// treatment — only the first time we see it. Once a
/// probe has been attempted for `fingerprint` (success or failure), further
/// renders for that same still-uncommitted fingerprint fall back to normal
/// `fetch_may_be_needed` scheduling, exactly like a non-token-change render,
/// so a persistently-failing new token doesn't get a live fetch on every
/// render. Success commits `token_fingerprint`, so `fingerprint` no longer
/// reads as "changed" at all — this only governs the failure path.
pub(super) fn is_fresh_token_change(state: &SharedUsageState, fingerprint: &str) -> bool {
    state.token_fingerprint.as_deref() != Some(fingerprint)
        && state.token_change_probe_fingerprint.as_deref() != Some(fingerprint)
}

/// Defaults to 60s when unset. An explicit `ttl` is honored as-is, including
/// values below 60 — the user has opted into more frequent polling.
///
/// `ttl = 0` would disable the fetch throttle entirely (every render issuing
/// an OAuth request), so it is clamped to 1s rather than rejected: a bad
/// usage_limits value must not take down the whole statusline.
pub(super) fn effective_interval(configured_ttl: Option<u64>) -> u64 {
    match configured_ttl {
        Some(0) => {
            tracing::warn!("cship.usage_limits.ttl = 0 would disable fetch throttling; using 1s");
            1
        }
        Some(ttl) => ttl,
        None => DEFAULT_API_INTERVAL_SECS,
    }
}

/// Earliest future reset epoch present in a usage snapshot, if any — used to
/// schedule the next poll for just after a known reset, so the new window
/// shows up promptly instead of a full interval later.
fn earliest_future_reset(data: &UsageLimitsData, now: u64) -> Option<u64> {
    [
        crate::cache::iso8601_to_epoch(&data.five_hour_resets_at),
        crate::cache::iso8601_to_epoch(&data.seven_day_resets_at),
    ]
    .into_iter()
    .flatten()
    .filter(|&e| e > now)
    .min()
}

/// Exponential backoff shared by every "keep failing, wait longer" outcome:
/// `base * 2^(consecutive_errors - 1)`, capped at `cap`. One formula, fed
/// different `base`/`cap` pairs per outcome, instead of two near-identical
/// hand-rolled versions (one for 429s, one for 5xx).
fn backoff_secs(base: u64, consecutive_errors: u32, cap: u64) -> u64 {
    let exponent = consecutive_errors.saturating_sub(1).min(10);
    base.saturating_mul(1_u64 << exponent).min(cap)
}

pub(super) fn apply_fetch_outcome(
    state: &mut SharedUsageState,
    outcome: crate::usage_limits::UsageFetchOutcome,
    now: u64,
    api_interval: u64,
    attempted_fingerprint: &str,
) {
    use crate::usage_limits::UsageFetchOutcome;
    match outcome {
        UsageFetchOutcome::Success(data) => {
            let reset = earliest_future_reset(&data, now);
            state.usage = Some(*data);
            state.usage_fetched_at_epoch = now;
            let ordinary_next = now.saturating_add(api_interval);
            let spacing = MIN_POLL_SPACING_SECS.min(api_interval);
            state.next_allowed_at_epoch = match reset {
                // Poll just after the reset instead of the regular poll when the
                // reset comes before it, or lands within `spacing` after it (a
                // regular poll then would only see the old window). Never
                // sooner than `spacing` from now, and a regular poll is never
                // delayed by more than `spacing`.
                Some(r)
                    if r.saturating_add(RESET_CONFIRMATION_BUFFER_SECS)
                        < ordinary_next.saturating_add(spacing) =>
                {
                    r.saturating_add(RESET_CONFIRMATION_BUFFER_SECS)
                        .max(now.saturating_add(spacing))
                }
                _ => ordinary_next,
            };
            state.rate_limit_until_epoch = 0;
            state.consecutive_errors = 0;
            state.failed_token_fingerprint = None;
            state.failed_token_retry_at_epoch = 0;
        }
        UsageFetchOutcome::RateLimited {
            retry_after_seconds,
        } => {
            state.consecutive_errors = state.consecutive_errors.saturating_add(1);
            let delay = retry_after_seconds
                .map(|retry_after| {
                    retry_after
                        .max(api_interval)
                        .min(MAX_RATE_LIMIT_BACKOFF_SECS)
                })
                .unwrap_or_else(|| {
                    backoff_secs(
                        api_interval,
                        state.consecutive_errors,
                        MAX_RATE_LIMIT_BACKOFF_SECS,
                    )
                });
            // Never poll more often than the configured ttl, even after an error.
            state.rate_limit_until_epoch = now.saturating_add(delay.max(api_interval));
            state.next_allowed_at_epoch = state.rate_limit_until_epoch;
        }
        UsageFetchOutcome::Unauthorized => {
            // Use the fingerprint that was actually attempted in this call,
            // not `state.token_fingerprint` — during a token-change probe
            // that still holds the *previous* (uncommitted) fingerprint, so
            // reading it here would blame the wrong token.
            state.failed_token_fingerprint = Some(attempted_fingerprint.to_string());
            // A rejected token is normally fixed by a token change, which
            // gets its own immediate probe. The same token is still retried,
            // but only at the longest backoff: a 401 can also be a passing
            // server-side fault, and without a retry the per-model and
            // extra-usage values would stay frozen until the next refresh.
            state.failed_token_retry_at_epoch =
                now.saturating_add(UNAUTHORIZED_RETRY_SECS.max(api_interval));
        }
        UsageFetchOutcome::NetworkError | UsageFetchOutcome::InvalidResponse => {
            state.consecutive_errors = state.consecutive_errors.saturating_add(1);
            state.next_allowed_at_epoch =
                now.saturating_add(TRANSIENT_ERROR_RETRY_SECS.max(api_interval));
        }
        UsageFetchOutcome::ServerError { .. } => {
            state.consecutive_errors = state.consecutive_errors.saturating_add(1);
            let delay = backoff_secs(TRANSIENT_ERROR_RETRY_SECS, state.consecutive_errors, 300);
            state.next_allowed_at_epoch = now.saturating_add(delay.max(api_interval));
        }
    }
}

#[cfg(test)]
#[path = "schedule_tests.rs"]
mod tests;
