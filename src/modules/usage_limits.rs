//! Usage limits module — renders 5h and 7d API utilization with time-to-reset.
//!
//! Per-model + extra-usage data comes from the cross-process shared
//! coordinator (`crate::usage_limits_state::resolve_shared_usage`), which
//! fetches from the Anthropic API at most once per the configured interval
//! (60s default, user-configurable via `ttl`) across all concurrent
//! `cship` processes. This module only merges that with the
//! freshest 5h/7d values from stdin and formats the result — it does not
//! drive scheduling or HTTP calls itself.
//!
//! [Source: architecture.md#src/modules/usage_limits.rs]

use crate::clock::now_epoch;
use crate::config::{CshipConfig, UsageLimitsConfig};
use crate::context::Context;
use crate::usage_limits::{UsageLimitsData, UsageWindow};

/// A single window's percentage + reset, tagged with which source produced it.
/// Reset and percentage always travel together so a merge can never pair one
/// source's pct with another source's reset (the bug this type exists to prevent).
#[derive(Debug, Clone, PartialEq)]
struct UsageWindowSnapshot {
    pct: f64,
    resets_at_epoch: Option<u64>,
    resets_at_iso: String,
}

impl UsageWindowSnapshot {
    fn new(pct: f64, epoch: Option<u64>, iso: &str) -> Self {
        let resets_at_epoch = resolve_epoch(epoch, iso);
        Self {
            pct,
            resets_at_epoch,
            resets_at_iso: iso.to_string(),
        }
    }
}

/// Result of merging a stdin and an API window snapshot for one period (5h or 7d).
#[derive(Debug, Clone, PartialEq, Default)]
struct MergedUsageWindow {
    pct: f64,
    resets_at_epoch: Option<u64>,
    resets_at_iso: String,
}

impl MergedUsageWindow {
    fn empty() -> Self {
        Self::default()
    }
}

impl From<&UsageWindowSnapshot> for MergedUsageWindow {
    fn from(s: &UsageWindowSnapshot) -> Self {
        Self {
            pct: s.pct,
            resets_at_epoch: s.resets_at_epoch,
            resets_at_iso: s.resets_at_iso.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowState {
    Live,
    Expired,
    Unknown,
}

fn classify_window(snapshot: &UsageWindowSnapshot, now: u64) -> WindowState {
    match snapshot.resets_at_epoch {
        Some(e) if e > now => WindowState::Live,
        Some(_) => WindowState::Expired,
        None => WindowState::Unknown,
    }
}

/// Same-window tolerance: reset timestamps within this many seconds of each
/// other are treated as the same underlying window (clock/rounding slop
/// between stdin's epoch and the API's ISO-parsed epoch).
const SAME_WINDOW_TOLERANCE_SECS: u64 = 60;

/// Merge a stdin and an API window snapshot for one period into a single
/// authoritative percentage + reset pair. See module docs / plan doc for the
/// full decision table (Phase 1, "Required Merge Rules").
fn merge_window(
    stdin: Option<UsageWindowSnapshot>,
    api: Option<UsageWindowSnapshot>,
    now: u64,
) -> MergedUsageWindow {
    let stdin_state = stdin.as_ref().map(|s| classify_window(s, now));
    let api_state = api.as_ref().map(|s| classify_window(s, now));

    match (&stdin, stdin_state, &api, api_state) {
        (Some(s), Some(WindowState::Live), Some(a), Some(WindowState::Live)) => {
            let s_reset = s.resets_at_epoch.unwrap();
            let a_reset = a.resets_at_epoch.unwrap();
            if s_reset.abs_diff(a_reset) <= SAME_WINDOW_TOLERANCE_SECS {
                if a.pct >= s.pct { a.into() } else { s.into() }
            } else if a_reset > s_reset {
                a.into()
            } else {
                s.into()
            }
        }
        (Some(s), Some(WindowState::Live), _, _) => s.into(),
        (_, _, Some(a), Some(WindowState::Live)) => a.into(),
        // API's unknown-reset pct is preferred over stdin's (API is account-wide),
        // so check it first — both arms produce the same shape, so one helper
        // covers "whichever side is Unknown" instead of two near-identical arms.
        (_, _, Some(a), Some(WindowState::Unknown)) => unknown_result(a.pct),
        (Some(s), Some(WindowState::Unknown), _, _) => unknown_result(s.pct),
        _ => MergedUsageWindow::empty(),
    }
}

/// Merge one window (5h or 7d, picked by `window`) across stdin and the API;
/// `None` when neither source has the window.
///
/// Stdin omits a window the account does not have (`five_hour` on plans with no
/// 5h limit), but a window can also be missing from a single payload. When stdin
/// lacks the window and the API data carries a real reading for it, keep that
/// instead of hiding a limit the account does have.
fn merge_source_windows(
    stdin: Option<&UsageLimitsData>,
    api: Option<&UsageLimitsData>,
    window: fn(&UsageLimitsData) -> Option<UsageWindow<'_>>,
    label: &str,
    now: u64,
) -> Option<MergedUsageWindow> {
    let stdin_w = stdin.and_then(window);
    let api_w = api
        .and_then(window)
        .filter(|w| stdin.is_none() || stdin_w.is_some() || w.has_reading());
    if stdin.is_some() && stdin_w.is_none() && api_w.is_some() {
        // The API returns `null` for a window the account lacks, so a real API
        // reading here means stdin dropped a window the account does have
        // (e.g. a renamed stdin field). That is unexpected, hence warn.
        tracing::warn!(
            "cship.usage_limits: {label} window absent from stdin rate_limits but present in the usage API; using the usage API's"
        );
    }
    if stdin_w.is_none() && api_w.is_none() {
        // Normal state on accounts without that limit, hence debug rather than warn.
        tracing::debug!("cship.usage_limits: {label} window absent from every source; hiding it");
        return None;
    }
    let snapshot =
        |w: UsageWindow<'_>| UsageWindowSnapshot::new(w.pct, w.resets_at_epoch, w.resets_at);
    Some(merge_window(
        stdin_w.map(snapshot),
        api_w.map(snapshot),
        now,
    ))
}

/// A pct with no trustworthy reset time attached — used whenever the
/// selected source's window state is `Unknown`.
fn unknown_result(pct: f64) -> MergedUsageWindow {
    MergedUsageWindow {
        pct,
        resets_at_epoch: None,
        resets_at_iso: String::new(),
    }
}

thread_local! {
    /// Per-render-cycle memo for `resolve_data`. Each render runs on a thread of
    /// its own: under Claude Code one process per prompt render, and under
    /// `cship codex-mcp` a fresh worker thread per read. So a thread-local cache
    /// effectively means "compute once per render cycle." When a status bar references multiple
    /// sub-tokens ($cship.usage_limits.opus, .sonnet, etc.), each token invokes
    /// `render` independently; without this cache each call would pay the full
    /// OAuth/cache lookup cost.
    static RESOLVE_CACHE: std::cell::RefCell<Option<Option<UsageLimitsData>>> =
        const { std::cell::RefCell::new(None) };
}

/// Shared data-fetch logic for the usage limits module and its sub-field renderers.
///
/// In production builds, memoized per process invocation via `RESOLVE_CACHE` so the
/// OAuth/cache lookup runs at most once per render cycle even when the user's
/// status bar references multiple sub-tokens (`$cship.usage_limits.opus`, `.sonnet`,
/// etc.). In test builds, memoization is bypassed: cargo's worker threads are
/// reused across tests, so a thread-local cache would leak state between unrelated
/// test cases. The memoization mechanism itself is exercised by
/// `resolve_data_memoized` in the test module.
#[cfg(not(test))]
fn resolve_data(ctx: &Context, cfg: &CshipConfig) -> Option<UsageLimitsData> {
    RESOLVE_CACHE.with(|c| {
        if let Some(cached) = c.borrow().as_ref() {
            return cached.clone();
        }
        let computed = resolve_data_uncached(ctx, cfg);
        *c.borrow_mut() = Some(computed.clone());
        computed
    })
}

#[cfg(test)]
fn resolve_data(ctx: &Context, cfg: &CshipConfig) -> Option<UsageLimitsData> {
    resolve_data_uncached(ctx, cfg)
}

/// Mirrors the pre-coordinator behavior: no live OAuth fetch without a
/// transcript_path, even if a token is available. A real Claude Code session
/// always sends one; input that doesn't (e.g. an integration test driving
/// the compiled binary directly with synthetic stdin) gets no credential
/// read and no HTTP call.
fn full_data_eligible(ctx: &Context) -> bool {
    ctx.transcript_path.is_some()
}

/// Per-model + extra-usage data from the cross-process shared coordinator.
///
/// Reads the real OAuth credential and, when eligible, drives a real HTTP
/// call and real cross-process cache file via
/// `usage_limits_state::resolve_shared_usage`. Token failure is non-fatal —
/// stdin data is still usable.
///
/// Three independent layers keep this from touching real credentials/network
/// where it shouldn't: `full_data_eligible` gates on `transcript_path` (this
/// function, both real and test contexts); the integration test harness
/// (`tests/common/mod.rs`) isolates `CLAUDE_HOME` so `get_oauth_token()` can't find
/// a real credential even when `transcript_path` is set; and `#[cfg(test)]`
/// replaces this whole function with a stub for `cargo test --lib`, since
/// `get_oauth_token()` reads whatever the *host machine* running unit tests
/// happens to have, with no test-injectable seam at that layer.
/// `resolve_shared_usage`'s own logic is covered directly by
/// `usage_limits_state::tests`; the full integration is a manual-verification
/// item (see the Task 4 plan, Phase 7).
#[cfg(not(test))]
fn resolve_full_data(ctx: &Context, ul_cfg: Option<&UsageLimitsConfig>) -> Option<UsageLimitsData> {
    if !full_data_eligible(ctx) {
        return None;
    }
    let token = match crate::platform::get_oauth_token() {
        Ok(t) => Some(t),
        Err(e) => {
            tracing::warn!("cship.usage_limits: credential retrieval failed: {e}");
            None
        }
    };
    crate::usage_limits_state::resolve_shared_usage(
        token.as_deref(),
        ul_cfg.and_then(|c| c.ttl),
        now_epoch(),
    )
    .usage
}

#[cfg(test)]
thread_local! {
    /// What the test-build `resolve_full_data` returns in place of the real
    /// OAuth/coordinator data. `None` (the default) means "no API data".
    /// Set through `tests::FullDataGuard`, which restores it on drop because
    /// cargo reuses worker threads between tests.
    static TEST_FULL_DATA: std::cell::RefCell<Option<UsageLimitsData>> =
        const { std::cell::RefCell::new(None) };
    /// How many times the test-build `resolve_full_data` ran on this thread.
    /// Lets tests assert the OAuth path was never entered (`stdin_only`), not
    /// only that its result went unused. Reset by `tests::FullDataGuard`.
    static TEST_FULL_DATA_CALLS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn resolve_full_data(
    _ctx: &Context,
    _ul_cfg: Option<&UsageLimitsConfig>,
) -> Option<UsageLimitsData> {
    TEST_FULL_DATA_CALLS.with(|n| n.set(n.get() + 1));
    TEST_FULL_DATA.with(|d| d.borrow().clone())
}

/// True when `[cship.usage_limits] stdin_only = true`: the module uses only
/// stdin `rate_limits` and never touches the OAuth credential or the API.
pub(crate) fn stdin_only(ul_cfg: Option<&UsageLimitsConfig>) -> bool {
    ul_cfg.and_then(|c| c.stdin_only) == Some(true)
}

/// Claude Code env vars that route a session to a third-party API provider, with
/// the provider name used in diagnostics. The statusline command is a child of
/// Claude Code, so it inherits them. Such a session is not billed against the
/// logged-in subscription, so that account's OAuth quota does not apply to it.
const THIRD_PARTY_PROVIDER_VARS: [(&str, &str); 3] = [
    ("CLAUDE_CODE_USE_BEDROCK", "Amazon Bedrock"),
    ("CLAUDE_CODE_USE_VERTEX", "Google Vertex AI"),
    ("CLAUDE_CODE_USE_FOUNDRY", "Microsoft Foundry"),
];

/// Truthy env value, as Claude Code reads its own flags: `1`, `true`, `yes` or
/// `on`, case-insensitive and ignoring surrounding whitespace. Anything else
/// (`0`, `false`, empty) is not set.
fn is_env_truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

/// The third-party provider the session uses, if any, looked up through
/// `lookup` (an env reader) so tests need not touch the process environment.
fn third_party_provider_with(lookup: impl Fn(&str) -> Option<String>) -> Option<&'static str> {
    THIRD_PARTY_PROVIDER_VARS
        .iter()
        .find(|(var, _)| lookup(var).is_some_and(|v| is_env_truthy(&v)))
        .map(|(_, name)| *name)
}

/// The third-party API provider (Bedrock, Vertex, Foundry) this Claude Code
/// session uses, or `None` for the default Anthropic API.
#[cfg(not(test))]
pub(crate) fn third_party_provider() -> Option<&'static str> {
    third_party_provider_with(|var| std::env::var(var).ok())
}

#[cfg(test)]
thread_local! {
    /// Env values the test-build `third_party_provider` reads instead of the
    /// process environment. Set through `tests::ProviderEnvGuard`.
    static TEST_PROVIDER_ENV: std::cell::RefCell<Vec<(String, String)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) fn third_party_provider() -> Option<&'static str> {
    TEST_PROVIDER_ENV.with(|env| {
        let env = env.borrow();
        third_party_provider_with(|var| env.iter().find(|(k, _)| k == var).map(|(_, v)| v.clone()))
    })
}

/// Stdin `rate_limits` always provides the freshest 5h/7d values (sent every render
/// by Claude Code; under Codex, `ctx.rate_limits` is filled from the Codex
/// snapshot instead, and under Antigravity CLI from its `quota` buckets).
/// Cache/OAuth provide per-model + extra usage data.
///
/// With `stdin_only = true`, under Codex or Antigravity CLI, or when the session uses a third-party
/// API provider (Bedrock, Vertex, Foundry), the OAuth path is skipped (no
/// credential read, no fetch). Otherwise a token failure is non-fatal: stdin data is still usable.
fn resolve_data_uncached(ctx: &Context, cfg: &CshipConfig) -> Option<UsageLimitsData> {
    let ul_cfg = cfg.usage_limits.as_ref();

    if ul_cfg.and_then(|c| c.disabled) == Some(true) {
        return None;
    }

    // Stdin provides the freshest 5h/7d values
    let stdin_data = data_from_stdin_rate_limits(ctx);
    // `stdin_only` skips the credential read and the API fetch entirely, not
    // just their result, so no keychain lookup happens on any render.
    // Codex and Antigravity CLI supply their own account's limits; the Anthropic
    // OAuth data would describe a different account (and can outlast Codex's 1s
    // read budget).
    let full_data = if stdin_only(ul_cfg) {
        tracing::debug!("cship.usage_limits: stdin_only set; skipping OAuth usage API");
        None
    } else if !ctx.host.has_claude_credentials() {
        tracing::debug!(
            "cship.usage_limits: {} host; skipping OAuth usage API",
            ctx.host.name()
        );
        None
    } else if let Some(provider) = third_party_provider() {
        // The OAuth quota belongs to the logged-in subscription, not to the
        // provider this session bills against, so showing it would mislead.
        tracing::debug!("cship.usage_limits: session uses {provider}; skipping OAuth usage API");
        None
    } else {
        resolve_full_data(ctx, ul_cfg)
    };

    let now = now_epoch();
    match (stdin_data, full_data) {
        (None, None) => None,
        (stdin, full) => {
            let five_h = merge_source_windows(
                stdin.as_ref(),
                full.as_ref(),
                UsageLimitsData::five_hour,
                "5h",
                now,
            );
            let seven_d = merge_source_windows(
                stdin.as_ref(),
                full.as_ref(),
                UsageLimitsData::seven_day,
                "7d",
                now,
            );
            let (five_hour_absent, seven_day_absent) = (five_h.is_none(), seven_d.is_none());
            let (five_h, seven_d) = (five_h.unwrap_or_default(), seven_d.unwrap_or_default());
            // Non-window fields (extra_usage_*, per-model breakdowns) only
            // ever come from `full` — prefer it as the base when present,
            // matching the previous `..full` spread; fall back to `stdin`
            // (whose non-window fields are all `Default`) when `full` is
            // absent, so the arm still produces a value in the
            // single-source stdin-only case.
            let base = full.unwrap_or_else(|| stdin.unwrap_or_default());
            Some(UsageLimitsData {
                five_hour_pct: five_h.pct,
                seven_day_pct: seven_d.pct,
                five_hour_resets_at: five_h.resets_at_iso,
                seven_day_resets_at: seven_d.resets_at_iso,
                five_hour_resets_at_epoch: five_h.resets_at_epoch,
                seven_day_resets_at_epoch: seven_d.resets_at_epoch,
                five_hour_absent,
                seven_day_absent,
                ..base
            })
        }
    }
}

/// True when the data carries no usable 5h or 7d window, which switches the
/// renderer into "extra-usage only" mode. On Claude Enterprise the API returns both
/// windows as `null`.
///
/// - Both windows absent: no signal.
/// - Exactly one absent: the source tells windows apart, so the other one is real
///   even at 0% with no reset time (a 5h-less account at the start of its week).
/// - Neither flagged absent: no signal only when both are at their zero state.
///   Cache entries written before the `*_absent` flags existed look like that for
///   Enterprise accounts.
pub(crate) fn lacks_standard_signal(data: &UsageLimitsData) -> bool {
    match (data.five_hour(), data.seven_day()) {
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
        (Some(five), Some(seven)) => !five.has_reading() && !seven.has_reading(),
    }
}

/// Apply threshold styling using the higher of 5h/7d utilization.
/// Falls back to `extra_usage_utilization` whenever both standard percentages
/// are zero — either because neither window is available (Enterprise plans,
/// where 5h/7d data is absent) or because a normal account's windows are
/// genuinely idle at 0%. `lacks_standard_signal` is not
/// checked here; this fallback is purely value-based, so it applies in both
/// cases.
fn apply_threshold(content: &str, data: &UsageLimitsData, cfg: &CshipConfig) -> String {
    let ul_cfg = cfg.usage_limits.as_ref();
    let window_pct = |w: Option<UsageWindow<'_>>| w.map_or(0.0, |w| w.pct);
    let standard_max = window_pct(data.five_hour()).max(window_pct(data.seven_day()));
    let pct = if standard_max > 0.0 {
        standard_max
    } else {
        data.extra_usage_utilization.unwrap_or(0.0)
    };
    crate::ansi::apply_style_with_threshold(
        content,
        Some(pct),
        ul_cfg.and_then(|c| c.style.as_deref()),
        ul_cfg.and_then(|c| c.warn_threshold),
        ul_cfg.and_then(|c| c.warn_style.as_deref()),
        ul_cfg.and_then(|c| c.critical_threshold),
        ul_cfg.and_then(|c| c.critical_style.as_deref()),
    )
}

/// Render the usage limits module.
///
/// On Pro/Max plans this is the 5h + 7d (+ optional per-model + optional extra)
/// composition produced by `format_output`; a window the source did not report
/// (the 5h one on accounts with no 5h limit) is left out. On Enterprise plans (where the API returns
/// 5h/7d as null), `render` short-circuits to the `extra_usage` section only.
pub fn render(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    let data = resolve_data(ctx, cfg)?;
    let default_ul_cfg = UsageLimitsConfig::default();
    let ul_cfg = cfg.usage_limits.as_ref().unwrap_or(&default_ul_cfg);

    let content = if lacks_standard_signal(&data) {
        format_extra_usage(&data, ul_cfg)?
    } else {
        format_output(&data, ul_cfg)
    };
    Some(apply_threshold(&content, &data, cfg))
}

/// Render only the per-model breakdown (opus, sonnet, cowork, oauth_apps, then any
/// model-scoped weekly limits such as fable).
pub fn render_per_model(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    let data = resolve_data(ctx, cfg)?;
    let default_ul_cfg = UsageLimitsConfig::default();
    let ul_cfg = cfg.usage_limits.as_ref().unwrap_or(&default_ul_cfg);
    let content = format_per_model(&data, ul_cfg);
    if content.is_empty() {
        return None;
    }
    Some(apply_threshold(&content, &data, cfg))
}

/// Which standard usage window a per-period token renders.
enum Period {
    FiveHour,
    SevenDay,
}

/// Render a single standard window (5h or 7d) as its own token, colored by *that
/// window's* utilization — unlike `$cship.usage_limits`, whose threshold color keys
/// off `max(5h, 7d)`. This lets `session` and `weekly` sit on separate lines, each
/// escalating independently. Returns `None` on plans without standard 5h/7d
/// windows (e.g. Enterprise) — unlike `render`, it does not fall back to the
/// extra-usage section, since this token is specifically the 5h/7d window.
/// A token also returns `None` when its own window is absent (the 5h one on
/// accounts with no 5h limit).
fn render_period(ctx: &Context, cfg: &CshipConfig, period: Period) -> Option<String> {
    let data = resolve_data(ctx, cfg)?;
    if lacks_standard_signal(&data) {
        return None;
    }
    let default_ul_cfg = UsageLimitsConfig::default();
    let ul_cfg = cfg.usage_limits.as_ref().unwrap_or(&default_ul_cfg);
    let now = now_epoch();

    let (window, window_secs, fmt) = match period {
        Period::FiveHour => (
            data.five_hour(),
            FIVE_HOUR_SECS,
            ul_cfg
                .five_hour_format
                .as_deref()
                .unwrap_or("5h: {pct}% resets in {reset}"),
        ),
        Period::SevenDay => (
            data.seven_day(),
            SEVEN_DAY_SECS,
            ul_cfg
                .seven_day_format
                .as_deref()
                .unwrap_or("7d: {pct}% resets in {reset}"),
        ),
    };
    let window = match window {
        Some(window) => window,
        None => {
            // Normal state on accounts without that limit, hence debug rather than warn.
            tracing::debug!("cship.usage_limits: window absent for this account; token hidden");
            return None;
        }
    };
    let pct = window.pct;
    let epoch = resolve_epoch(window.resets_at_epoch, window.resets_at);

    let content = format_period_part(fmt, pct, epoch, window_secs, now, ul_cfg);
    Some(apply_own_threshold(&content, pct, ul_cfg))
}

/// Apply threshold styling using the token's own percentage, for tokens that
/// show a single number (`session`, `weekly`, and the per-model tokens).
fn apply_own_threshold(content: &str, pct: f64, ul_cfg: &UsageLimitsConfig) -> String {
    crate::ansi::apply_style_with_threshold(
        content,
        Some(pct),
        ul_cfg.style.as_deref(),
        ul_cfg.warn_threshold,
        ul_cfg.warn_style.as_deref(),
        ul_cfg.critical_threshold,
        ul_cfg.critical_style.as_deref(),
    )
}

/// Render only the 5-hour (session) window, colored by its own utilization.
pub fn render_five_hour(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_period(ctx, cfg, Period::FiveHour)
}

/// Render only the 7-day (weekly) window, colored by its own utilization.
pub fn render_seven_day(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_period(ctx, cfg, Period::SevenDay)
}

/// Render a single model's usage (opus, sonnet, cowork, or oauth), colored by
/// that model's own utilization rather than `max(5h, 7d)`.
fn render_model(
    ctx: &Context,
    cfg: &CshipConfig,
    name: &str,
    pct: impl FnOnce(&UsageLimitsData) -> Option<f64>,
    resets_at: impl FnOnce(&UsageLimitsData) -> &Option<String>,
    fmt: impl FnOnce(&UsageLimitsConfig) -> Option<&str>,
) -> Option<String> {
    let data = resolve_data(ctx, cfg)?;
    let default_ul_cfg = UsageLimitsConfig::default();
    let ul_cfg = cfg.usage_limits.as_ref().unwrap_or(&default_ul_cfg);
    let pct = pct(&data);
    let content = format_single_model(name, pct, resets_at(&data), fmt(ul_cfg))?;
    Some(apply_own_threshold(&content, pct?, ul_cfg))
}

/// Render only the opus 7-day usage.
pub fn render_opus(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_model(
        ctx,
        cfg,
        "opus",
        |d| d.seven_day_opus_pct,
        |d| &d.seven_day_opus_resets_at,
        |c| c.opus_format.as_deref(),
    )
}

/// Render only the sonnet 7-day usage.
pub fn render_sonnet(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_model(
        ctx,
        cfg,
        "sonnet",
        |d| d.seven_day_sonnet_pct,
        |d| &d.seven_day_sonnet_resets_at,
        |c| c.sonnet_format.as_deref(),
    )
}

/// Render only the cowork 7-day usage.
pub fn render_cowork(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_model(
        ctx,
        cfg,
        "cowork",
        |d| d.seven_day_cowork_pct,
        |d| &d.seven_day_cowork_resets_at,
        |c| c.cowork_format.as_deref(),
    )
}

/// Render only the oauth_apps 7-day usage.
pub fn render_oauth_apps(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_model(
        ctx,
        cfg,
        "oauth",
        |d| d.seven_day_oauth_apps_pct,
        |d| &d.seven_day_oauth_apps_resets_at,
        |c| c.oauth_apps_format.as_deref(),
    )
}

/// Format override for a model-scoped weekly limit: `fable_format` for `fable`,
/// then `model_formats.<key>`. `None` means the `"<key> {pct}%"` default.
fn scoped_model_format<'a>(cfg: &'a UsageLimitsConfig, key: &str) -> Option<&'a str> {
    let dedicated = match key {
        "fable" => cfg.fable_format.as_deref(),
        _ => None,
    };
    dedicated.or_else(|| {
        cfg.model_formats
            .as_ref()
            .and_then(|m| m.get(key))
            .map(String::as_str)
    })
}

/// Render one model-scoped weekly limit from the usage API's `limits` list,
/// looked up by its key (see `crate::usage_limits::model_limit_key`). Returns
/// `None` when the account has no such limit: the API lists none for it, or no
/// API data is used at all (stdin path, `stdin_only`, Codex, third-party
/// provider). That is a normal plan state, so it logs at debug.
pub fn render_scoped_model(ctx: &Context, cfg: &CshipConfig, key: &str) -> Option<String> {
    let data = resolve_data(ctx, cfg)?;
    let default_ul_cfg = UsageLimitsConfig::default();
    let ul_cfg = cfg.usage_limits.as_ref().unwrap_or(&default_ul_cfg);
    let limit = match data.model_weekly_limits.get(key) {
        Some(l) => l,
        None => {
            tracing::debug!(
                "cship.usage_limits: no weekly {key} limit reported for this account; hiding the token"
            );
            return None;
        }
    };
    let content = format_single_model(
        key,
        Some(limit.pct),
        &limit.resets_at,
        scoped_model_format(ul_cfg, key),
    )?;
    Some(apply_own_threshold(&content, limit.pct, ul_cfg))
}

/// Render only the Fable weekly limit.
pub fn render_fable(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_scoped_model(ctx, cfg, "fable")
}

/// Render only the extra usage section.
pub fn render_extra_usage(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    let data = resolve_data(ctx, cfg)?;
    let default_ul_cfg = UsageLimitsConfig::default();
    let ul_cfg = cfg.usage_limits.as_ref().unwrap_or(&default_ul_cfg);
    let content = format_extra_usage(&data, ul_cfg)?;
    Some(apply_threshold(&content, &data, cfg))
}

/// Extract usage limits from `ctx.rate_limits`: the field Claude Code sends via
/// stdin, or the Codex snapshot's limits under `cship codex-mcp`. This avoids the OAuth API call entirely when the data is available.
/// `resets_at` is a Unix epoch in the stdin payload; stored directly to avoid a
/// round-trip through ISO 8601 formatting and re-parsing.
///
/// Only falls back to `None` (triggering the OAuth path) when `ctx.rate_limits` is absent.
/// Partial data (absent `five_hour`, `seven_day`, or `used_percentage`) is handled per field:
/// - absent `five_hour` / `seven_day` → `five_hour_absent` / `seven_day_absent`, so that
///   segment is not rendered (unless the usage API reports the window, see the merge
///   in `resolve_data_uncached`)
/// - absent `used_percentage` within a present period → pct `0.0`
fn data_from_stdin_rate_limits(ctx: &Context) -> Option<UsageLimitsData> {
    let rl = ctx.rate_limits.as_ref()?; // None here → use OAuth path

    let (five_pct, five_epoch) = match rl.five_hour.as_ref() {
        Some(five) => (five.used_percentage.unwrap_or(0.0), five.resets_at),
        None => {
            // Normal state on accounts without a 5h limit, hence debug rather than warn.
            tracing::debug!(
                "rate_limits.five_hour absent from stdin; treating the 5h window as absent"
            );
            (0.0, None)
        }
    };
    let (seven_pct, seven_epoch) = match rl.seven_day.as_ref() {
        Some(seven) => (seven.used_percentage.unwrap_or(0.0), seven.resets_at),
        None => {
            // Normal state on accounts without a 7d limit (Enterprise), hence debug.
            tracing::debug!(
                "rate_limits.seven_day absent from stdin; treating the 7d window as absent"
            );
            (0.0, None)
        }
    };

    Some(UsageLimitsData {
        five_hour_pct: five_pct,
        seven_day_pct: seven_pct,
        five_hour_resets_at_epoch: five_epoch,
        seven_day_resets_at_epoch: seven_epoch,
        five_hour_absent: rl.five_hour.is_none(),
        seven_day_absent: rl.seven_day.is_none(),
        ..Default::default()
    })
}

/// Reset-window lengths, used for pace calculation.
const FIVE_HOUR_SECS: u64 = 18_000;
const SEVEN_DAY_SECS: u64 = 604_800;

/// Upper bound on `{bar}` width. A statusline is narrow, and this caps the
/// string `render_bar` allocates from an over-large `bar_width`.
const MAX_BAR_WIDTH: usize = 200;

/// Render a proportional Unicode bar for `pct` (0..=100) using the module's bar config.
///
/// The fill count comes from `crate::bar::filled_slots` (shared with
/// `context_bar`), with the bar full at 100%. Width defaults to
/// `crate::bar::DEFAULT_BAR_WIDTH` and is clamped to `MAX_BAR_WIDTH`. Fill/empty glyphs and width are
/// configurable via `bar_filled_char` / `bar_empty_char` / `bar_width`.
fn render_bar(pct: f64, cfg: &UsageLimitsConfig) -> String {
    let width = cfg
        .bar_width
        .map(|w| (w as usize).min(MAX_BAR_WIDTH))
        .unwrap_or(crate::bar::DEFAULT_BAR_WIDTH);
    let filled = crate::bar::filled_slots(pct, 100.0, width);
    let empty = width - filled;
    let filled_char = cfg.bar_filled_char.as_deref().unwrap_or("█");
    let empty_char = cfg.bar_empty_char.as_deref().unwrap_or("░");
    filled_char.repeat(filled) + &empty_char.repeat(empty)
}

/// Substitute all per-period placeholders (including `{bar}`) into `fmt`.
///
/// `window_secs` is the reset-window length used for the `{pace}` calculation
/// (`FIVE_HOUR_SECS` for the 5h window, `SEVEN_DAY_SECS` for the 7d window).
fn format_period_part(
    fmt: &str,
    pct: f64,
    epoch: Option<u64>,
    window_secs: u64,
    now: u64,
    cfg: &UsageLimitsConfig,
) -> String {
    let pct_str = format!("{:.0}", pct);
    let remaining_str = format!("{:.0}", (100.0 - pct).max(0.0));
    let reset_str = format_reset(epoch, now);
    let reset_at_str = format_reset_at(epoch, now);
    let pace_str = format_pace(calculate_pace(pct, epoch, window_secs, now));
    let out = fmt
        .replace("{pct}", &pct_str)
        .replace("{remaining}", &remaining_str)
        .replace("{reset}", &reset_str)
        .replace("{reset_at}", &reset_at_str)
        .replace("{pace}", &pace_str);
    // Substitute `{bar}` last, and only when referenced: the (potentially large)
    // bar string is then built solely when needed, and its glyphs are never
    // re-scanned for the other placeholders.
    if out.contains("{bar}") {
        out.replace("{bar}", &render_bar(pct, cfg))
    } else {
        out
    }
}

/// Format usage data using configurable format strings.
///
/// Placeholders in format strings (all occurrences are substituted):
/// - `{pct}` — percentage used as integer (e.g. `"23"`)
/// - `{remaining}` — percentage remaining as integer (e.g. `"77"`)
/// - `{reset}` — time-until-reset string (e.g. `"4h12m"`)
/// - `{reset_at}` — absolute local reset time (e.g. `"7:42 PM"` or `"Mon 9:00 AM"`)
/// - `{pace}` — signed pace string (e.g. `"+20%"`, `"-15%"`, `"?"`)
/// - `{bar}` — proportional Unicode bar for this period (e.g. `"████░░░░░░"`)
///
/// Per-model breakdowns (opus, sonnet, cowork, oauth_apps) are appended when
/// the API returns non-null data. Extra usage is appended when enabled.
///
/// Defaults (backwards compatible with pre-7.2 hardcoded output):
/// - `five_hour_format`: `"5h: {pct}% resets in {reset}"`
/// - `seven_day_format`: `"7d: {pct}% resets in {reset}"`
/// - `separator`: `" | "`
fn format_output(data: &UsageLimitsData, cfg: &UsageLimitsConfig) -> String {
    let sep = cfg.separator.as_deref().unwrap_or(" | ");
    let now = now_epoch();

    let five_h_fmt = cfg
        .five_hour_format
        .as_deref()
        .unwrap_or("5h: {pct}% resets in {reset}");
    let seven_d_fmt = cfg
        .seven_day_format
        .as_deref()
        .unwrap_or("7d: {pct}% resets in {reset}");

    // A window the source did not report is left out.
    let mut parts: Vec<String> = Vec::new();
    for (window, fmt, window_secs) in [
        (data.five_hour(), five_h_fmt, FIVE_HOUR_SECS),
        (data.seven_day(), seven_d_fmt, SEVEN_DAY_SECS),
    ] {
        if let Some(w) = window {
            let epoch = resolve_epoch(w.resets_at_epoch, w.resets_at);
            parts.push(format_period_part(fmt, w.pct, epoch, window_secs, now, cfg));
        }
    }

    if cfg.show_per_model.unwrap_or(false) {
        let per_model = format_per_model(data, cfg);
        if !per_model.is_empty() {
            parts.push(per_model);
        }
    }

    if let Some(extra) = format_extra_usage(data, cfg) {
        parts.push(extra);
    }

    parts.join(sep)
}

/// Format a single model's usage into a string. Returns `None` if the model has no data.
fn format_single_model(
    name: &str,
    pct: Option<f64>,
    resets_at: &Option<String>,
    fmt_override: Option<&str>,
) -> Option<String> {
    let pct = pct?;
    let now = now_epoch();
    const SEVEN_DAY_SECS: u64 = 604_800;

    let pct_str = format!("{:.0}", pct);
    let remaining_str = format!("{:.0}", (100.0 - pct).max(0.0));
    let model_epoch = resets_at
        .as_ref()
        .and_then(|s| crate::cache::iso8601_to_epoch(s));
    let reset_str = match model_epoch {
        Some(_) => format_reset(model_epoch, now),
        None => "?".to_string(),
    };
    let reset_at_str = format_reset_at(model_epoch, now);
    let pace_str = format_pace(calculate_pace(pct, model_epoch, SEVEN_DAY_SECS, now));
    let default_fmt;
    let fmt: &str = match fmt_override {
        Some(f) => f,
        None => {
            default_fmt = format!("{name} {{pct}}%");
            &default_fmt
        }
    };
    Some(
        fmt.replace("{pct}", &pct_str)
            .replace("{remaining}", &remaining_str)
            .replace("{reset}", &reset_str)
            .replace("{reset_at}", &reset_at_str)
            .replace("{pace}", &pace_str),
    )
}

/// Format the per-model breakdown (opus, sonnet, cowork, oauth_apps, then any
/// model-scoped weekly limits such as fable).
/// Returns an empty string when no per-model data is present.
fn format_per_model(data: &UsageLimitsData, cfg: &UsageLimitsConfig) -> String {
    let sep = cfg.separator.as_deref().unwrap_or(" | ");
    let parts: Vec<String> = model_entries(data, cfg)
        .into_iter()
        .filter_map(|(name, pct, resets_at, fmt)| format_single_model(name, pct, resets_at, fmt))
        .collect();
    parts.join(sep)
}

/// Return the list of (name, pct, resets_at, format_override) for all per-model entries:
/// the fixed `seven_day_*` breakdowns, then each model-scoped weekly limit by key.
#[allow(clippy::type_complexity)]
fn model_entries<'a>(
    data: &'a UsageLimitsData,
    cfg: &'a UsageLimitsConfig,
) -> Vec<(&'a str, Option<f64>, &'a Option<String>, Option<&'a str>)> {
    let mut entries = vec![
        (
            "opus",
            data.seven_day_opus_pct,
            &data.seven_day_opus_resets_at,
            cfg.opus_format.as_deref(),
        ),
        (
            "sonnet",
            data.seven_day_sonnet_pct,
            &data.seven_day_sonnet_resets_at,
            cfg.sonnet_format.as_deref(),
        ),
        (
            "cowork",
            data.seven_day_cowork_pct,
            &data.seven_day_cowork_resets_at,
            cfg.cowork_format.as_deref(),
        ),
        (
            "oauth",
            data.seven_day_oauth_apps_pct,
            &data.seven_day_oauth_apps_resets_at,
            cfg.oauth_apps_format.as_deref(),
        ),
    ];
    // A scoped limit that repeats a fixed row already holding a value (the API
    // may list Opus both as `seven_day_opus` and as a `weekly_scoped` entry)
    // would show that model twice, so the fixed row wins.
    let fixed_with_value: Vec<&str> = entries
        .iter()
        .filter(|(_, pct, _, _)| pct.is_some())
        .map(|(name, _, _, _)| *name)
        .collect();
    let scoped: Vec<_> = data
        .model_weekly_limits
        .iter()
        .filter(|(key, _)| !fixed_with_value.contains(&key.as_str()))
        .map(|(key, limit)| {
            (
                key.as_str(),
                Some(limit.pct),
                &limit.resets_at,
                scoped_model_format(cfg, key),
            )
        })
        .collect();
    entries.extend(scoped);
    entries
}

/// Format the extra usage section. Returns `None` when extra usage is absent or disabled.
///
/// `{active}` glyph rules:
/// - Pro/Max: `⚡` when either 5h or 7d utilization is at 100%, else `💤`.
/// - Enterprise (no 5h/7d signal): `⚡` once `extra_usage_utilization` exceeds
///   `warn_threshold`, or for any non-zero utilization when no threshold is
///   configured. Otherwise `💤`.
fn format_extra_usage(data: &UsageLimitsData, cfg: &UsageLimitsConfig) -> Option<String> {
    if data.extra_usage_enabled != Some(true) {
        return None;
    }
    let eu_pct = data
        .extra_usage_utilization
        .map(|v| format!("{v:.0}"))
        .unwrap_or_else(|| "?".into());
    // The Anthropic OAuth usage API reports `used_credits` and `monthly_limit`
    // in cents (smallest currency unit). Divide by 100 for dollar display.
    let eu_used = data
        .extra_usage_used_credits
        .map(|v| format!("{:.2}", v / 100.0))
        .unwrap_or_else(|| "?".into());
    let eu_limit = data
        .extra_usage_monthly_limit
        .map(|v| format!("{:.2}", v / 100.0))
        .unwrap_or_else(|| "?".into());
    let eu_remaining_credits = match (
        data.extra_usage_monthly_limit,
        data.extra_usage_used_credits,
    ) {
        (Some(limit), Some(used)) => format!("{:.2}", (limit - used).max(0.0) / 100.0),
        _ => "?".into(),
    };
    let maxed = |w: Option<UsageWindow<'_>>| w.is_some_and(|w| w.pct >= 100.0);
    let active = if maxed(data.five_hour()) || maxed(data.seven_day()) {
        "\u{26a1}" // ⚡
    } else if lacks_standard_signal(data) {
        let threshold = cfg.warn_threshold.unwrap_or(0.0);
        match data.extra_usage_utilization {
            Some(u) if u > threshold => "\u{26a1}", // ⚡
            _ => "\u{1f4a4}",                       // 💤
        }
    } else {
        "\u{1f4a4}" // 💤
    };
    let eu_fmt = cfg
        .extra_usage_format
        .as_deref()
        .unwrap_or("{active} extra: {pct}% (${used}/${limit})");
    if eu_fmt.contains("{remaining}") {
        tracing::warn!(
            "`extra_usage_format` contains `{{remaining}}` which is no longer substituted; \
             use `{{remaining_credits}}` for the dollar amount remaining"
        );
    }
    Some(
        eu_fmt
            .replace("{active}", active)
            .replace("{pct}", &eu_pct)
            .replace("{used}", &eu_used)
            .replace("{limit}", &eu_limit)
            .replace("{remaining_credits}", &eu_remaining_credits),
    )
}

/// Resolve a reset epoch: prefer a pre-computed epoch, fall back to parsing an ISO 8601 string.
fn resolve_epoch(epoch: Option<u64>, iso: &str) -> Option<u64> {
    epoch.or_else(|| crate::cache::iso8601_to_epoch(iso))
}

/// Format a resolved epoch as a human-readable time-until string.
/// `None` → `"?"`, past → `"now"`, otherwise `"4h12m"` / `"3d2h"` / `"45m"`.
fn format_reset(epoch: Option<u64>, now: u64) -> String {
    match epoch {
        None => "?".to_string(),
        Some(e) if now >= e => "now".to_string(),
        Some(e) => format_remaining_secs(e - now),
    }
}

/// Format a resolved epoch as an absolute local clock time.
/// `None` → `"?"`, past → `"now"`, same local date as `now` → `"7:42 PM"`,
/// a later local date → `"Mon 9:00 AM"`.
fn format_reset_at(epoch: Option<u64>, now: u64) -> String {
    match epoch {
        None => "?".to_string(),
        Some(e) if now >= e => "now".to_string(),
        Some(e) => match (epoch_to_local(e), epoch_to_local(now)) {
            (Some(reset), Some(today)) if reset.date_naive() == today.date_naive() => {
                reset.format("%-I:%M %p").to_string()
            }
            (Some(reset), _) => reset.format("%a %-I:%M %p").to_string(),
            _ => "?".to_string(),
        },
    }
}

/// Convert Unix epoch seconds to the local-timezone equivalent.
fn epoch_to_local(secs: u64) -> Option<chrono::DateTime<chrono::Local>> {
    chrono::DateTime::from_timestamp(secs as i64, 0).map(|utc| utc.with_timezone(&chrono::Local))
}

/// Format a number of remaining seconds as a compact human-readable string.
///
/// Shared arithmetic used by `format_reset`.
///
/// - < 1 hour → `"45m"`
/// - < 1 day → `"4h12m"`
/// - >= 1 day → `"3d2h"`
fn format_remaining_secs(secs: u64) -> String {
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;
    if days > 0 {
        format!("{}d{}h", days, hours % 24)
    } else if hours > 0 {
        format!("{}h{}m", hours, mins % 60)
    } else {
        format!("{}m", mins)
    }
}

/// Calculate pace: how far ahead or behind linear consumption the user is.
///
/// Returns `Some(pace)` where positive = headroom, negative = over-pace.
/// Returns `None` when `resets_at_epoch` is unavailable or already in the past
/// (an expired window has no meaningful pace — `format_pace(None)` renders `"?"`).
fn calculate_pace(
    used_pct: f64,
    resets_at_epoch: Option<u64>,
    window_secs: u64,
    now: u64,
) -> Option<f64> {
    let reset = resets_at_epoch?;
    if reset <= now {
        return None;
    }
    let remaining = reset - now;
    let elapsed = window_secs.saturating_sub(remaining);
    let elapsed_fraction = elapsed as f64 / window_secs as f64;
    let expected_pct = elapsed_fraction * 100.0;
    Some(expected_pct - used_pct)
}

/// Format a pace value as a signed percentage string.
/// Positive → "+20%", negative → "-15%", None → "?".
fn format_pace(pace: Option<f64>) -> String {
    match pace {
        Some(p) => {
            let rounded = p.round() as i64;
            if rounded >= 0 {
                format!("+{rounded}%")
            } else {
                format!("{rounded}%")
            }
        }
        None => "?".to_string(),
    }
}

#[cfg(test)]
#[path = "usage_limits_tests.rs"]
mod tests;
