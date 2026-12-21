use super::*;
use crate::usage_limits::UsageLimitsData;
use crate::usage_limits_state::tests::iso_at;

fn default_state_at(now: u64) -> SharedUsageState {
    let mut s = SharedUsageState::default_state();
    s.next_allowed_at_epoch = now; // eligible immediately unless overridden
    s
}

#[test]
fn test_effective_interval_defaults_to_60_when_unset() {
    assert_eq!(effective_interval(None), 60);
}

#[test]
fn test_effective_interval_honors_configured_value_below_default() {
    assert_eq!(effective_interval(Some(30)), 30);
}

#[test]
fn test_effective_interval_honors_configured_value_above_default() {
    assert_eq!(effective_interval(Some(600)), 600);
}

#[test]
fn test_fetch_eligible_when_next_allowed_in_past() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    state.next_allowed_at_epoch = now - 1;
    assert!(fetch_may_be_needed(&state, "fp-1", now));
}

#[test]
fn test_fetch_not_eligible_before_next_allowed() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    state.next_allowed_at_epoch = now + 100;
    assert!(!fetch_may_be_needed(&state, "fp-1", now));
}

#[test]
fn test_fetch_not_eligible_during_rate_limit_cooldown() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    state.next_allowed_at_epoch = now - 1;
    state.rate_limit_until_epoch = now + 500;
    assert!(!fetch_may_be_needed(&state, "fp-1", now));
}

/// A 401 is a timed block like any other backoff: the rejected token is
/// retried once `next_allowed_at_epoch` passes, not suppressed forever.
#[test]
fn test_fetch_eligible_again_for_rejected_token_once_backoff_elapses() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    apply_fetch_outcome(
        &mut state,
        crate::usage_limits::UsageFetchOutcome::Unauthorized,
        now,
        180,
        "fp-1",
    );
    assert!(!fetch_may_be_needed(
        &state,
        "fp-1",
        now + UNAUTHORIZED_RETRY_SECS - 1
    ));
    assert!(fetch_may_be_needed(
        &state,
        "fp-1",
        now + UNAUTHORIZED_RETRY_SECS
    ));
    // Another token sharing this state is not held back by that 401.
    assert!(fetch_may_be_needed(&state, "fp-other", now));
}

#[test]
fn test_apply_success_outcome_clears_backoff_and_sets_next_allowed() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    state.consecutive_errors = 3;
    state.rate_limit_until_epoch = now + 900;
    let data = UsageLimitsData::default();
    apply_fetch_outcome(
        &mut state,
        crate::usage_limits::UsageFetchOutcome::Success(Box::new(data)),
        now,
        180,
        "fp-1",
    );
    assert_eq!(state.consecutive_errors, 0);
    assert_eq!(state.rate_limit_until_epoch, 0);
    assert_eq!(state.next_allowed_at_epoch, now + 180);
    assert!(state.usage.is_some());
}

#[test]
fn test_apply_rate_limited_outcome_honors_retry_after_within_bounds() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    apply_fetch_outcome(
        &mut state,
        crate::usage_limits::UsageFetchOutcome::RateLimited {
            retry_after_seconds: Some(400),
        },
        now,
        180,
        "fp-1",
    );
    assert_eq!(state.rate_limit_until_epoch, now + 400);
    assert_eq!(state.next_allowed_at_epoch, now + 400);
}

#[test]
fn test_apply_rate_limited_outcome_clamps_retry_after_below_interval_up_to_interval() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    apply_fetch_outcome(
        &mut state,
        crate::usage_limits::UsageFetchOutcome::RateLimited {
            retry_after_seconds: Some(30),
        },
        now,
        180,
        "fp-1",
    );
    assert_eq!(state.rate_limit_until_epoch, now + 180);
}

#[test]
fn test_apply_rate_limited_outcome_caps_retry_after_at_900() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    apply_fetch_outcome(
        &mut state,
        crate::usage_limits::UsageFetchOutcome::RateLimited {
            retry_after_seconds: Some(5000),
        },
        now,
        180,
        "fp-1",
    );
    assert_eq!(state.rate_limit_until_epoch, now + 900);
}

#[test]
fn test_apply_rate_limited_outcome_missing_retry_after_uses_exponential_backoff() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    state.consecutive_errors = 2; // this will become the 3rd consecutive error
    apply_fetch_outcome(
        &mut state,
        crate::usage_limits::UsageFetchOutcome::RateLimited {
            retry_after_seconds: None,
        },
        now,
        180,
        "fp-1",
    );
    // exponent = consecutive_errors.saturating_sub(1).min(10) using the
    // POST-increment count (3 - 1 = 2) => 180 * 2^2 = 720
    assert_eq!(state.rate_limit_until_epoch, now + 720);
}

#[test]
fn test_apply_network_error_keeps_previous_snapshot_and_retries_after_ttl() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    state.usage = Some(UsageLimitsData {
        five_hour_pct: 42.0,
        ..Default::default()
    });
    apply_fetch_outcome(
        &mut state,
        crate::usage_limits::UsageFetchOutcome::NetworkError,
        now,
        180,
        "fp-1",
    );
    assert_eq!(state.usage.as_ref().unwrap().five_hour_pct, 42.0);
    // Retry is never sooner than the configured ttl.
    assert_eq!(state.next_allowed_at_epoch, now + 180);
}

/// With a ttl shorter than the transient-error retry delay, the longer
/// retry delay applies.
#[test]
fn test_apply_network_error_with_short_ttl_retries_in_30s() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    apply_fetch_outcome(
        &mut state,
        crate::usage_limits::UsageFetchOutcome::NetworkError,
        now,
        10,
        "fp-1",
    );
    assert_eq!(state.next_allowed_at_epoch, now + 30);
}

#[test]
fn test_apply_unauthorized_outcome_sets_failed_token_fingerprint() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    state.token_fingerprint = Some("fp-current".to_string());
    apply_fetch_outcome(
        &mut state,
        crate::usage_limits::UsageFetchOutcome::Unauthorized,
        now,
        180,
        "fp-current",
    );
    assert_eq!(
        state.failed_token_fingerprint,
        Some("fp-current".to_string())
    );
    assert_eq!(
        state.failed_token_retry_at_epoch,
        now + UNAUTHORIZED_RETRY_SECS
    );
}

/// A ttl longer than the 401 backoff still wins: errors never retry
/// sooner than ttl.
#[test]
fn test_apply_unauthorized_outcome_never_retries_sooner_than_ttl() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    apply_fetch_outcome(
        &mut state,
        crate::usage_limits::UsageFetchOutcome::Unauthorized,
        now,
        3_600,
        "fp-1",
    );
    assert_eq!(state.failed_token_retry_at_epoch, now + 3_600);
    assert!(fetch_may_be_needed(&state, "fp-other", now));
}

/// A ttl near the top of the range must not overflow the schedule.
#[test]
fn test_apply_outcomes_do_not_overflow_with_huge_ttl() {
    use crate::usage_limits::UsageFetchOutcome as O;
    let now = 2_000_000;
    for outcome in [
        O::Success(Box::default()),
        O::RateLimited {
            retry_after_seconds: None,
        },
        O::Unauthorized,
        O::NetworkError,
        O::ServerError { status: 500 },
    ] {
        let mut state = default_state_at(now);
        apply_fetch_outcome(&mut state, outcome, now, u64::MAX, "fp-1");
        assert_eq!(next_fetch_epoch(&state, "fp-1"), u64::MAX);
    }
}

/// Bug 2: during a token-change probe, `state.token_fingerprint` still
/// holds the *previous* (uncommitted) fingerprint at the point
/// `apply_fetch_outcome` runs. A 401 for the newly-attempted fingerprint
/// must blame the fingerprint that was actually attempted, not the
/// stale previous one, or `failed_token_fingerprint` can never correctly
/// suppress retries for the actual bad token.
#[test]
fn test_apply_unauthorized_outcome_blames_attempted_fingerprint_not_stale_previous() {
    let now = 2_000_000;
    let mut state = default_state_at(now);
    state.token_fingerprint = Some("fp-old-stale".to_string());
    apply_fetch_outcome(
        &mut state,
        crate::usage_limits::UsageFetchOutcome::Unauthorized,
        now,
        180,
        "fp-new-attempted",
    );
    assert_eq!(
        state.failed_token_fingerprint,
        Some("fp-new-attempted".to_string())
    );
    assert_ne!(state.failed_token_fingerprint, state.token_fingerprint);
}

// -------------------------------------------------------------------
// Bug 1: a token-change bypass probe must be spent at most once per
// newly-arrived fingerprint — a persistently-failing new token must not
// get a live fetch attempt on every render.
// -------------------------------------------------------------------

#[test]
fn test_is_fresh_token_change_true_for_never_seen_fingerprint() {
    let state = SharedUsageState::default_state();
    assert!(is_fresh_token_change(&state, "fp-new"));
}

#[test]
fn test_is_fresh_token_change_false_once_committed() {
    let mut state = SharedUsageState::default_state();
    state.token_fingerprint = Some("fp-new".to_string());
    assert!(!is_fresh_token_change(&state, "fp-new"));
}

#[test]
fn test_is_fresh_token_change_false_after_probe_already_spent() {
    let mut state = SharedUsageState::default_state();
    state.token_fingerprint = Some("fp-old".to_string());
    state.token_change_probe_fingerprint = Some("fp-new".to_string());
    assert!(!is_fresh_token_change(&state, "fp-new"));
}

#[test]
fn test_is_fresh_token_change_true_for_different_fingerprint_than_spent_probe() {
    let mut state = SharedUsageState::default_state();
    state.token_fingerprint = Some("fp-old".to_string());
    state.token_change_probe_fingerprint = Some("fp-some-other-new".to_string());
    assert!(is_fresh_token_change(&state, "fp-new"));
}

#[test]
fn test_backoff_secs_doubles_per_error_and_caps() {
    assert_eq!(backoff_secs(180, 1, 900), 180); // 180 * 2^0
    assert_eq!(backoff_secs(180, 2, 900), 360); // 180 * 2^1
    assert_eq!(backoff_secs(180, 3, 900), 720); // 180 * 2^2
    assert_eq!(backoff_secs(180, 4, 900), 900); // 180 * 2^3 = 1440, capped
}

#[test]
fn test_effective_interval_clamps_zero_ttl() {
    assert_eq!(effective_interval(Some(0)), 1);
    assert_eq!(effective_interval(Some(5)), 5);
    assert_eq!(effective_interval(None), DEFAULT_API_INTERVAL_SECS);
}

// ── next-poll scheduling around window resets, and backoff vs ttl ─────────

/// Success outcome for a snapshot whose 5h window resets at `reset_epoch`
/// (None = no known reset), applied with the given ttl; returns the
/// scheduled `next_allowed_at_epoch`.
fn next_after_success(now: u64, ttl: u64, reset_epoch: Option<u64>) -> u64 {
    let mut state = default_state_at(now);
    let data = UsageLimitsData {
        five_hour_resets_at: reset_epoch.map(iso_at).unwrap_or_default(),
        ..Default::default()
    };
    apply_fetch_outcome(
        &mut state,
        crate::usage_limits::UsageFetchOutcome::Success(Box::new(data)),
        now,
        ttl,
        "fp-1",
    );
    state.next_allowed_at_epoch
}

/// A reset before the regular poll pulls the next poll forward to just
/// after it, so the new window shows up promptly.
#[test]
fn test_success_reset_before_regular_poll_polls_just_after_reset() {
    let now = 2_000_000;
    assert_eq!(next_after_success(now, 600, Some(now + 100)), now + 105);
}

/// A reset more than one interval away must not delay the regular poll.
#[test]
fn test_success_reset_beyond_regular_poll_does_not_delay_it() {
    let now = 2_000_000;
    // ttl 600: regular poll at +600; reset at +1190 is well beyond it.
    assert_eq!(next_after_success(now, 600, Some(now + 1190)), now + 600);
}

/// A reset landing just after the regular poll replaces it: polling at the
/// regular time would only see the old window.
#[test]
fn test_success_reset_just_after_regular_poll_replaces_it() {
    let now = 2_000_000;
    assert_eq!(next_after_success(now, 600, Some(now + 610)), now + 615);
}

/// ...but only within the spacing window; a later reset keeps the regular poll.
#[test]
fn test_success_reset_after_spacing_window_keeps_regular_poll() {
    let now = 2_000_000;
    // regular poll at +600; reset+5 = +635 is 35s later (> 30s spacing).
    assert_eq!(next_after_success(now, 600, Some(now + 630)), now + 600);
}

/// Two polls are never scheduled closer than the minimum spacing, even
/// when a reset is imminent.
#[test]
fn test_success_imminent_reset_respects_min_spacing() {
    let now = 2_000_000;
    assert_eq!(next_after_success(now, 600, Some(now + 3)), now + 30);
}

/// The spacing never exceeds a short user-configured ttl.
#[test]
fn test_success_min_spacing_is_capped_by_short_ttl() {
    let now = 2_000_000;
    assert_eq!(next_after_success(now, 10, Some(now + 3)), now + 10);
}

#[test]
fn test_success_without_reset_uses_regular_interval() {
    let now = 2_000_000;
    assert_eq!(next_after_success(now, 600, None), now + 600);
}

/// Errors must never make polling more frequent than the configured ttl.
#[test]
fn test_errors_never_poll_more_often_than_ttl() {
    use crate::usage_limits::UsageFetchOutcome;
    let now = 2_000_000;
    let ttl = 3600;
    let cases = [
        UsageFetchOutcome::RateLimited {
            retry_after_seconds: Some(30),
        },
        UsageFetchOutcome::RateLimited {
            retry_after_seconds: Some(5000),
        },
        UsageFetchOutcome::RateLimited {
            retry_after_seconds: None,
        },
        UsageFetchOutcome::ServerError { status: 503 },
        UsageFetchOutcome::NetworkError,
        UsageFetchOutcome::InvalidResponse,
    ];
    for outcome in cases {
        let label = format!("{outcome:?}");
        let mut state = default_state_at(now);
        apply_fetch_outcome(&mut state, outcome, now, ttl, "fp-1");
        assert!(
            state.next_allowed_at_epoch >= now + ttl,
            "{label}: next poll {}s away, below ttl {ttl}s",
            state.next_allowed_at_epoch - now
        );
    }
}
