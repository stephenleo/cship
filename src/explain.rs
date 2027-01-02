//! `cship explain` subcommand — shows each native module's rendered value and config source.

pub(crate) const SAMPLE_CONTEXT: &str = include_str!("sample_context.json");
const SAMPLE_CONTEXT_PATH: &str = ".config/cship/sample-context.json";
/// Hint for data Claude Code sends on every render: when it is missing, the
/// usual cause is that cship is not wired as the status line.
const WIRING_HINT: &str = "Ensure Claude Code is running, then run `cship doctor` to check that cship is wired as its statusLine.";

/// Run the explain subcommand and return the formatted output as a String.
/// `main.rs` is the sole stdout writer — this function only builds the string.
/// Reads from real stdin; uses `run_with_reader` for testable injection.
pub fn run(config_override: Option<&std::path::Path>) -> String {
    run_with_reader(config_override, std::io::stdin())
}

/// Testable entry point — accepts an injected reader instead of real stdin.
/// `main.rs` is the sole stdout writer; this function only builds the string.
pub(crate) fn run_with_reader(
    config_override: Option<&std::path::Path>,
    reader: impl std::io::Read,
) -> String {
    let (ctx, creation_notes) = load_context(reader);
    let workspace_dir = ctx
        .workspace
        .as_ref()
        .and_then(|w| w.current_dir.as_deref());
    let result = crate::config::load_with_source(config_override, workspace_dir);
    let cfg = result.config;
    let source = result.source;

    // Pre-compute module column width from actual names so long names never overflow.
    let mod_w = crate::modules::ALL_NATIVE_MODULES
        .iter()
        .map(|s| s.len())
        .max()
        .unwrap_or(40)
        + 1;
    const VAL_W: usize = 30;
    const CFG_W: usize = 22; // "[cship.context_window]" = 22 chars

    let mut lines = Vec::new();
    lines.push(format!("cship explain — using config: {source}"));
    lines.push(String::new());
    lines.push(format!(
        "{:<mod_w$} {:<VAL_W$} {}",
        "Module", "Value", "Config"
    ));
    lines.push("─".repeat(mod_w + 1 + VAL_W + 1 + CFG_W));

    let mut none_modules: Vec<(&str, String, String)> = Vec::new();

    for &module_name in crate::modules::ALL_NATIVE_MODULES {
        let value = crate::modules::render_module(module_name, &ctx, &cfg);
        let display_value = match &value {
            Some(s) => crate::ansi::strip_ansi(s),
            None => "(empty)".to_string(),
        };
        let config_col = config_section_for(module_name, &cfg);
        // Truncate display_value to VAL_W chars so long path values don't push Config column right.
        // Use char-aware counting to avoid splitting multi-byte characters (e.g. ░, █).
        let display_value = if display_value.chars().count() > VAL_W {
            let truncated: String = display_value.chars().take(VAL_W - 1).collect();
            format!("{truncated}…")
        } else {
            display_value
        };

        let display_name = if value.is_none() {
            let (error, remediation) = error_hint_for(module_name, &ctx, &cfg);
            none_modules.push((module_name, error, remediation));
            format!("⚠ {module_name}")
        } else {
            module_name.to_string()
        };

        lines.push(format!(
            "{:<mod_w$} {:<VAL_W$} {}",
            display_name, display_value, config_col
        ));
    }

    // Hints section for modules that returned None
    if !none_modules.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "─── Hints for modules showing (empty) {}",
            "─".repeat(34)
        ));
        for (name, error, remediation) in &none_modules {
            lines.push(String::new());
            lines.push(format!("⚠ {name}"));
            lines.push(format!("  Error: {error}"));
            lines.push(format!("  Hint:  {remediation}"));
        }
    }

    // Sample file creation notes
    if !creation_notes.is_empty() {
        lines.push(String::new());
        lines.push(format!("─── Note {}", "─".repeat(59)));
        lines.push(String::new());
        for note in &creation_notes {
            lines.push(format!("i  {note}"));
        }
    }

    lines.join("\n")
}

fn load_context(reader: impl std::io::Read) -> (crate::context::Context, Vec<String>) {
    use std::io::IsTerminal;
    let mut notes = Vec::new();

    // 1. If stdin is not a TTY, read from the injected reader
    if !std::io::stdin().is_terminal() {
        match crate::context::from_reader(reader) {
            Ok(ctx) => return (ctx, notes),
            Err(e) => {
                tracing::warn!(
                    "cship explain: failed to parse stdin JSON: {e} — falling back to sample context"
                );
            }
        }
    }

    // 2. Try ~/.config/cship/sample-context.json
    if let Ok(home) = std::env::var("HOME") {
        let sample_path = std::path::Path::new(&home).join(SAMPLE_CONTEXT_PATH);
        if sample_path.exists() {
            if let Ok(content) = std::fs::read_to_string(&sample_path)
                && let Ok(ctx) = crate::context::from_reader(content.as_bytes())
            {
                return (ctx, notes);
            }
        } else {
            // File does not exist — create it from the embedded template
            if let Some(parent) = sample_path.parent()
                && std::fs::create_dir_all(parent).is_ok()
                && std::fs::write(&sample_path, SAMPLE_CONTEXT).is_ok()
            {
                notes.push(format!(
                    "Created sample context at {}. Edit it to test different threshold scenarios.",
                    sample_path.display()
                ));
            }
        }
    }

    // 3. Use embedded template (always succeeds — compile-time guarantee)
    let ctx = serde_json::from_str(SAMPLE_CONTEXT)
        .expect("embedded sample_context.json must be valid — this is a compile-time guarantee");
    (ctx, notes)
}

fn is_disabled(name: &str, cfg: &crate::config::CshipConfig) -> bool {
    let top = name.strip_prefix("cship.").unwrap_or(name);
    let segment = top.split('.').next().unwrap_or(top);
    match segment {
        "model" => cfg.model.as_ref().and_then(|m| m.disabled).unwrap_or(false),
        "cost" => cfg.cost.as_ref().and_then(|m| m.disabled).unwrap_or(false),
        "context_bar" => cfg
            .context_bar
            .as_ref()
            .and_then(|m| m.disabled)
            .unwrap_or(false),
        "context_window" => cfg
            .context_window
            .as_ref()
            .and_then(|m| m.disabled)
            .unwrap_or(false),
        "vim" => cfg.vim.as_ref().and_then(|m| m.disabled).unwrap_or(false),
        "compactions" => cfg
            .compactions
            .as_ref()
            .and_then(|m| m.disabled)
            .unwrap_or(false),
        "agent" => cfg.agent.as_ref().and_then(|m| m.disabled).unwrap_or(false),
        "effort" => cfg
            .effort
            .as_ref()
            .and_then(|m| m.disabled)
            .unwrap_or(false),
        "cycle_mode" => cfg
            .cycle_mode
            .as_ref()
            .and_then(|m| m.disabled)
            .unwrap_or(false),
        "cwd" | "session_id" | "transcript_path" | "version" | "output_style" => cfg
            .session
            .as_ref()
            .and_then(|m| m.disabled)
            .unwrap_or(false),
        "workspace" => cfg
            .workspace
            .as_ref()
            .and_then(|m| m.disabled)
            .unwrap_or(false),
        "git_branch" => cfg
            .git_branch
            .as_ref()
            .and_then(|m| m.disabled)
            .unwrap_or(false),
        "usage_limits" => cfg
            .usage_limits
            .as_ref()
            .and_then(|m| m.disabled)
            .unwrap_or(false),
        "account" => cfg
            .account
            .as_ref()
            .and_then(|m| m.disabled)
            .unwrap_or(false),
        _ => false,
    }
}

/// Pick the `usage_limits` hint for a token that rendered nothing although a
/// credential is present, based on the cached API data:
///   1. Enterprise per-window / per-model sub-token: inherently absent, since
///      Enterprise only exposes monthly credits.
///   2. Enterprise main token with extra_usage disabled: the plan has neither
///      usage windows nor extra credits.
///   3. 5h or 7d sub-token on an account without that window.
///   4. Anything else: the "fetch failed" hint.
fn usage_limits_hint_from_cache(
    top: &str,
    cached: Option<&crate::usage_limits::UsageLimitsData>,
) -> (String, String) {
    use crate::modules::usage_limits::lacks_standard_signal;
    let is_five_hour_subtoken = matches!(top, "usage_limits.five_hour" | "usage_limits.session");
    // Sub-tokens that require a standard 5h/7d signal and so are
    // inherently absent on Enterprise (per-window and per-model).
    let is_seven_day_subtoken = matches!(top, "usage_limits.seven_day" | "usage_limits.weekly");
    let is_plan_specific_subtoken = is_five_hour_subtoken
        || is_seven_day_subtoken
        || matches!(
            top,
            "usage_limits.per_model"
                | "usage_limits.opus"
                | "usage_limits.sonnet"
                | "usage_limits.fable"
                | "usage_limits.cowork"
                | "usage_limits.oauth_apps"
        );
    match cached {
        Some(d) if lacks_standard_signal(d) && is_plan_specific_subtoken => (
            "the 5h/7d and per-model breakdowns are unavailable on this plan".into(),
            "Claude Enterprise reports usage via monthly credits (`extra_usage`) only. Use `$cship.usage_limits` or `$cship.usage_limits.extra_usage` instead.".into(),
        ),
        Some(d) if lacks_standard_signal(d) && d.extra_usage_enabled != Some(true) => (
            "usage_limits returned no data — your plan reports no usage windows or extra credits".into(),
            "If you're on Claude Enterprise, ask your admin to verify extra-credit billing is enabled for your account.".into(),
        ),
        Some(d) if d.five_hour().is_none() && is_five_hour_subtoken => (
            "this account has no 5-hour usage window".into(),
            "Nothing is wrong: the usage API reports no 5-hour limit for this account. Use `$cship.usage_limits.weekly` or `$cship.usage_limits` instead.".into(),
        ),
        Some(d) if d.seven_day().is_none() && is_seven_day_subtoken => (
            "this account has no 7-day usage window".into(),
            "Nothing is wrong: the usage API reports no 7-day limit for this account. Use `$cship.usage_limits.session` or `$cship.usage_limits` instead.".into(),
        ),
        Some(d) if top == "usage_limits.fable" && !d.model_weekly_limits.contains_key("fable") => (
            "this account has no weekly Fable limit".into(),
            "Nothing is wrong: the usage API lists no Fable-scoped weekly limit for this account, so the token stays hidden until one appears.".into(),
        ),
        _ => (
            "usage_limits returned no data — credential present but API fetch failed".into(),
            "Your Claude Code token may have expired. Re-authenticate by opening Claude Code and completing the login flow, then run `cship explain` again.".into(),
        ),
    }
}

fn error_hint_for(
    name: &str,
    ctx: &crate::context::Context,
    cfg: &crate::config::CshipConfig,
) -> (String, String) {
    let top = name.strip_prefix("cship.").unwrap_or(name);
    let segment = top.split('.').next().unwrap_or(top);
    if is_disabled(name, cfg) {
        return (
            "module explicitly disabled in config".into(),
            format!(
                "Remove `disabled = true` from the [cship.{segment}] section in starship.toml."
            ),
        );
    }
    match segment {
        "model" => (
            "model data absent from Claude Code context".into(),
            WIRING_HINT.into(),
        ),
        "cost" => (
            "cost data absent from Claude Code context".into(),
            WIRING_HINT.into(),
        ),
        "context_bar" | "context_window" => (
            "context_window data absent from Claude Code context (may be absent early in a session)".into(),
            "Ensure Claude Code is running. Context window data appears after the first API response.".into(),
        ),
        "compactions"
            if ctx.host == crate::context::Host::Antigravity
                && matches!(top, "compactions.auto" | "compactions.manual") =>
        {
            (
                "Antigravity CLI does not record whether a compaction was auto or manual".into(),
                "Use `$cship.compactions` for the total instead.".into(),
            )
        }
        "compactions" => (
            "no compactions in this session yet, or transcript_path absent".into(),
            "Nothing is wrong if the session has not been compacted: the token stays hidden at 0. Set `show_zero = true` under [cship.compactions] to always show it.".into(),
        ),
        "vim" => (
            "vim mode data absent — vim mode may not be enabled".into(),
            "Enable vim mode: add \"vim.mode\": \"INSERT\" to ~/.claude/settings.json.".into(),
        ),
        "agent" => (
            "agent data absent — no agent session active".into(),
            "Agent data is only present during agent sessions. Start an agent session or use the --agent flag.".into(),
        ),
        "effort" => (
            "effort data absent — the active model may not support the effort parameter".into(),
            "The effort level appears only on models that support the reasoning-effort parameter. Switch to such a model, or adjust it mid-session with /effort.".into(),
        ),
        "cycle_mode" => (
            "cycle_mode absent: the agent is in its default mode".into(),
            "Nothing is wrong. Antigravity CLI sends cycle_mode only in plan, auto or accept-edits mode.".into(),
        ),
        "cwd" | "session_id" | "transcript_path" | "version" | "output_style" => (
            "session field absent from Claude Code context".into(),
            WIRING_HINT.into(),
        ),
        "workspace" => (
            "workspace data absent from Claude Code context".into(),
            WIRING_HINT.into(),
        ),
        "git_branch" => (
            "not inside a git repository, or its .git could not be read".into(),
            "cship reads .git/HEAD from workspace.current_dir (or cwd) and its parents. Start Claude Code inside a git repository, or run a render with RUST_LOG=warn to see why .git could not be read.".into(),
        ),
        "usage_limits"
            if crate::modules::usage_limits::stdin_only(cfg.usage_limits.as_ref()) =>
        {
            // No credential probe: with `stdin_only` the render path never reads
            // one, so its state can't be why this token is empty.
            let is_window_token = matches!(
                top,
                "usage_limits"
                    | "usage_limits.session"
                    | "usage_limits.five_hour"
                    | "usage_limits.weekly"
                    | "usage_limits.seven_day"
            );
            if is_window_token {
                (
                    "usage_limits returned no data: stdin_only is set and Claude Code's session JSON had no rate_limits value for this token".into(),
                    "With `stdin_only = true` the 5h/7d values come only from the `rate_limits` field Claude Code sends on Pro/Max plans. It may be missing entirely, or it may omit a window your plan has no limit for. Remove `stdin_only` to fall back to the usage API.".into(),
                )
            } else {
                (
                    "this token needs the usage API, which stdin_only turns off".into(),
                    "Per-model and extra-usage values come only from the usage API. Remove `stdin_only = true` from [cship.usage_limits], or drop this token from your format.".into(),
                )
            }
        }
        "usage_limits" if !ctx.host.has_claude_credentials() => {
            // No credential probe: the render path skips the OAuth lookup under
            // a non-Claude host, so its state can't be the cause.
            let host = ctx.host.name();
            (
                format!("usage_limits returned no data: under {host} only the host's own limits are shown, and the session JSON had none for this token"),
                format!("The Claude usage API is skipped under {host}. Per-model and extra-usage tokens have no {host} source; the 5h/7d windows show only when {host} reports them."),
            )
        }
        "usage_limits" if crate::modules::usage_limits::third_party_provider().is_some() => {
            // No credential probe: the render path skips the OAuth lookup for a
            // third-party provider session, so its state can't be the cause.
            let provider = crate::modules::usage_limits::third_party_provider().unwrap_or_default();
            (
                format!("usage_limits returned no data: this session uses {provider}, so the OAuth usage API is skipped"),
                "Subscription quotas do not apply to third-party API providers, so only `rate_limits` from Claude Code's session JSON can render here. Unset CLAUDE_CODE_USE_BEDROCK / CLAUDE_CODE_USE_VERTEX / CLAUDE_CODE_USE_FOUNDRY to use your Claude subscription instead.".into(),
            )
        }
        "usage_limits" => {
            // Probe credential state to distinguish missing token from expired token.
            // NOTE: This arm spawns a subprocess or reads a file — acceptable for the
            // interactive `cship explain` command but must NOT be called from the
            // rendering hot path (main.rs pipeline).
            match crate::platform::get_oauth_token() {
                Err(msg) if msg.contains("credentials not found") => (
                    "usage_limits returned no data — no Claude Code credential found".into(),
                    "Authenticate by opening Claude Code and completing the login flow, then run `cship explain` again.".into(),
                ),
                Ok(token) => {
                    // Last known data for *this* token only: the shared state may
                    // still hold a previous account's usage until the switch commits.
                    let fingerprint = crate::platform::token_fingerprint(&token);
                    let cached = crate::usage_limits_state::displayable_usage(
                        &crate::usage_limits_state::load_state_or_default(),
                        &fingerprint,
                    );
                    usage_limits_hint_from_cache(top, cached.as_ref())
                }
                Err(_) => (
                    "usage_limits returned no data — credential appears malformed or tool unavailable".into(),
                    "Re-authenticate by opening Claude Code and completing the login flow, then run `cship explain` again.".into(),
                ),
            }
        }
        "account" => {
            // CSHIP_ACCOUNT takes priority over the keychain in the render path
            // (see modules::account::resolve_profile), so a set-but-unparseable
            // value is the real root cause here, not a missing/expired credential.
            if let Ok(raw) = std::env::var("CSHIP_ACCOUNT")
                && !raw.trim().is_empty()
                && crate::modules::account::parse_account_env(&raw).is_none()
            {
                return (
                    "account returned no data — CSHIP_ACCOUNT is set but not valid JSON".into(),
                    "Check the CSHIP_ACCOUNT value passed by your launcher; it must be compact JSON matching the account profile shape (e.g. organization_name, account_display_name).".into(),
                );
            }
            // The render path skips the OAuth lookup under a non-Claude host or a
            // third-party provider session, so credential state can't be the cause.
            if !ctx.host.has_claude_credentials() {
                let host = ctx.host.name();
                return (
                    format!("account returned no data: under {host} the Claude account lookup is skipped"),
                    "The Claude login describes a different account here. Set CSHIP_ACCOUNT to show an account.".into(),
                );
            }
            if let Some(provider) = crate::modules::usage_limits::third_party_provider() {
                return (
                    format!("account returned no data: this session uses {provider}, so the OAuth account lookup is skipped"),
                    "The logged-in Claude subscription does not apply to third-party API providers. Unset CLAUDE_CODE_USE_BEDROCK / CLAUDE_CODE_USE_VERTEX / CLAUDE_CODE_USE_FOUNDRY to show your Claude account instead.".into(),
                );
            }
            // The account module renders nothing when the OAuth credential is
            // missing/malformed, or when it is present but the profile fetch
            // failed (and no fingerprint-matching stale cache is available).
            // Probe credential state to give the right remediation.
            // NOTE: like the `usage_limits` arm, this reads a credential —
            // acceptable for interactive `cship explain`, never the hot path.
            match crate::platform::get_oauth_token() {
                Err(msg) if msg.contains("credentials not found") => (
                    "account returned no data — no Claude Code credential found".into(),
                    "Authenticate by opening Claude Code and completing the login flow, then run `cship explain` again.".into(),
                ),
                Ok(_) => (
                    "account returned no data — credential present but profile fetch failed".into(),
                    "Your Claude Code token may have expired, or the account profile API was unreachable. Re-authenticate by opening Claude Code and completing the login flow, then run `cship explain` again.".into(),
                ),
                Err(_) => (
                    "account returned no data — credential appears malformed or tool unavailable".into(),
                    "Re-authenticate by opening Claude Code and completing the login flow, then run `cship explain` again.".into(),
                ),
            }
        }
        _ => (
            "module returned no value".into(),
            "Check cship configuration and ensure Claude Code is running.".into(),
        ),
    }
}

fn config_section_for(module_name: &str, cfg: &crate::config::CshipConfig) -> &'static str {
    let top = module_name.strip_prefix("cship.").unwrap_or(module_name);
    let segment = top.split('.').next().unwrap_or(top);
    match segment {
        "model" if cfg.model.is_some() => "[cship.model]",
        "cost" if cfg.cost.is_some() => "[cship.cost]",
        "context_bar" if cfg.context_bar.is_some() => "[cship.context_bar]",
        "context_window" if cfg.context_window.is_some() => "[cship.context_window]",
        "vim" if cfg.vim.is_some() => "[cship.vim]",
        "compactions" if cfg.compactions.is_some() => "[cship.compactions]",
        "agent" if cfg.agent.is_some() => "[cship.agent]",
        "effort" if cfg.effort.is_some() => "[cship.effort]",
        "cycle_mode" if cfg.cycle_mode.is_some() => "[cship.cycle_mode]",
        "cwd" | "session_id" | "transcript_path" | "version" | "output_style"
            if cfg.session.is_some() =>
        {
            "[cship.session]"
        }
        "workspace" if cfg.workspace.is_some() => "[cship.workspace]",
        "git_branch" if cfg.git_branch.is_some() => "[cship.git_branch]",
        "usage_limits" if cfg.usage_limits.is_some() => "[cship.usage_limits]",
        "account" if cfg.account.is_some() => "[cship.account]",
        _ => "(default)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CshipConfig, ModelConfig};
    use crate::context::{Context, Model};

    /// Test helper — calls `run_with_reader` with empty stdin to avoid hanging in non-TTY
    /// environments (CI, Bash tool, piped `cargo test`).
    fn run_test(config_override: Option<&std::path::Path>) -> String {
        run_with_reader(config_override, std::io::Cursor::new(b""))
    }

    #[test]
    fn test_run_returns_header_with_using_config() {
        let output = run_test(None);
        assert!(
            output.contains("using config:"),
            "expected 'using config:' in output: {output}"
        );
    }

    #[test]
    fn test_run_contains_all_module_names() {
        let output = run_test(None);
        assert!(
            output.contains("cship.model"),
            "expected 'cship.model' in output"
        );
        assert!(
            output.contains("cship.cost"),
            "expected 'cship.cost' in output"
        );
        assert!(
            output.contains("cship.context_bar"),
            "expected 'cship.context_bar' in output"
        );
        assert!(
            output.contains("cship.vim"),
            "expected 'cship.vim' in output"
        );
    }

    #[test]
    fn test_strip_ansi_removes_escape_codes() {
        let styled = "\x1b[1;32mSonnet\x1b[0m";
        assert_eq!(crate::ansi::strip_ansi(styled), "Sonnet");
    }

    #[test]
    fn test_strip_ansi_leaves_plain_text_unchanged() {
        assert_eq!(crate::ansi::strip_ansi("plain text"), "plain text");
    }

    #[test]
    fn test_config_section_for_model_with_config() {
        let cfg = CshipConfig {
            model: Some(crate::config::ModelConfig::default()),
            ..Default::default()
        };
        assert_eq!(config_section_for("cship.model", &cfg), "[cship.model]");
    }

    #[test]
    fn test_config_section_for_model_without_config() {
        let cfg = CshipConfig::default();
        assert_eq!(config_section_for("cship.model", &cfg), "(default)");
    }

    #[test]
    fn test_config_section_for_effort_with_config() {
        let cfg = CshipConfig {
            effort: Some(crate::config::EffortConfig::default()),
            ..Default::default()
        };
        // Both the alias and the sub-token resolve to the [cship.effort] section.
        assert_eq!(config_section_for("cship.effort", &cfg), "[cship.effort]");
        assert_eq!(
            config_section_for("cship.effort.level", &cfg),
            "[cship.effort]"
        );
    }

    #[test]
    fn test_effort_disabled_detected() {
        let cfg = CshipConfig {
            effort: Some(crate::config::EffortConfig {
                disabled: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(is_disabled("cship.effort", &cfg));
        // The hint should report the explicit-disable case, not the absent-data case.
        let (status, _) = error_hint_for("cship.effort", &Context::default(), &cfg);
        assert!(status.contains("disabled"), "status: {status}");
    }

    #[test]
    fn test_compactions_disabled_and_zero_hints() {
        let cfg = CshipConfig {
            compactions: Some(crate::config::CompactionsConfig {
                disabled: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(is_disabled("cship.compactions.auto", &cfg));
        assert_eq!(
            config_section_for("cship.compactions", &cfg),
            "[cship.compactions]"
        );
        let (status, _) = error_hint_for("cship.compactions", &Context::default(), &cfg);
        assert!(status.contains("disabled"), "status: {status}");

        let (status, hint) = error_hint_for(
            "cship.compactions",
            &Context::default(),
            &CshipConfig::default(),
        );
        assert!(status.contains("no compactions"), "status: {status}");
        assert!(hint.contains("show_zero"), "hint: {hint}");
    }

    #[test]
    fn test_effort_absent_hint_mentions_model_support() {
        // No effort config, no effort in context → effort-specific absent hint.
        let (status, _) =
            error_hint_for("cship.effort", &Context::default(), &CshipConfig::default());
        assert!(status.contains("effort"), "status: {status}");
        assert!(
            status.contains("model"),
            "expected the hint to mention model support: {status}"
        );
    }

    #[test]
    fn test_load_context_embedded_fallback_is_valid() {
        let ctx: Result<Context, _> = serde_json::from_str(SAMPLE_CONTEXT);
        assert!(
            ctx.is_ok(),
            "embedded sample_context.json must parse as Context"
        );
    }

    #[test]
    fn test_run_with_config_override_does_not_panic() {
        let bad_path = Some(std::path::PathBuf::from("/nonexistent/path.toml"));
        let output = run_test(bad_path.as_deref());
        assert!(output.contains("using config:"));
    }

    #[test]
    fn test_load_with_source_respects_workspace_dir() {
        // Verify that load_with_source accepts workspace_dir parameter (H1 fix)
        let result = crate::config::load_with_source(None, Some("/nonexistent/dir"));
        // Should fall through to global (starship.toml or cship.toml) or default without panicking
        assert!(
            matches!(
                result.source,
                crate::config::ConfigSource::Global(_)
                    | crate::config::ConfigSource::DedicatedFile(_)
                    | crate::config::ConfigSource::Default
            ),
            "expected Global, DedicatedFile, or Default source for nonexistent workspace dir"
        );
    }

    #[test]
    fn test_run_output_shows_sample_model_value() {
        // The embedded sample_context.json has model.display_name = "Sonnet"
        let ctx: Context = serde_json::from_str(SAMPLE_CONTEXT).unwrap();
        let cfg = CshipConfig::default();
        let value = crate::modules::render_module("cship.model", &ctx, &cfg);
        assert!(value.is_some());
        let stripped = crate::ansi::strip_ansi(&value.unwrap());
        assert!(
            stripped.contains("Sonnet"),
            "expected Sonnet in: {stripped}"
        );
    }

    #[test]
    fn test_run_with_valid_context_shows_model_in_explain_column() {
        let model_ctx = Context {
            model: Some(Model {
                display_name: Some("TestModel".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let cfg = CshipConfig::default();
        let value = crate::modules::render_module("cship.model", &model_ctx, &cfg);
        let stripped = crate::ansi::strip_ansi(&value.unwrap_or_default());
        assert!(stripped.contains("TestModel"));
    }

    #[test]
    fn test_run_shows_warning_indicator_for_none_module() {
        // run_test() loads the embedded sample context — cship.context_window.exceeds_200k
        // returns None because sample context value is below 200k threshold.
        let output = run_test(None);
        assert!(
            output.contains("⚠ cship.context_window.exceeds_200k"),
            "expected '⚠ cship.context_window.exceeds_200k' in output: {output}"
        );
    }

    #[test]
    fn test_run_shows_hint_section_for_none_module() {
        let output = run_test(None);
        assert!(
            output.contains("Hints for modules"),
            "expected hints section in output: {output}"
        );
    }

    #[test]
    fn test_run_shows_error_reason_in_hint() {
        let output = run_test(None);
        // model data absent hint should appear since sample context has model data,
        // but other modules like vim will be absent
        assert!(
            output.contains("absent"),
            "expected 'absent' in hint output: {output}"
        );
    }

    #[test]
    fn test_error_hint_for_disabled_module_returns_disabled_text() {
        let cfg = CshipConfig {
            model: Some(ModelConfig {
                disabled: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        };
        let ctx = Context {
            model: Some(Model {
                display_name: Some("Sonnet".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        };
        // Even with model data present, disabled=true makes it return None
        let value = crate::modules::render_module("cship.model", &ctx, &cfg);
        assert!(value.is_none(), "disabled module must return None");
        let (error, remediation) = error_hint_for("cship.model", &ctx, &cfg);
        assert!(
            error.contains("disabled"),
            "expected 'disabled' in error hint: {error}"
        );
        assert!(
            remediation.contains("[cship.model]"),
            "expected specific section '[cship.model]' in remediation: {remediation}"
        );
    }

    #[test]
    fn test_is_disabled_returns_true_for_disabled_model() {
        let cfg = CshipConfig {
            model: Some(ModelConfig {
                disabled: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(
            is_disabled("cship.model", &cfg),
            "is_disabled should return true when model.disabled = Some(true)"
        );
    }

    #[test]
    fn test_is_disabled_returns_false_for_enabled_model() {
        let cfg = CshipConfig::default();
        assert!(
            !is_disabled("cship.model", &cfg),
            "is_disabled should return false when model config is absent"
        );
    }

    // Tests for the usage_limits credential-aware hint branches (TD3).
    // The exact branch taken depends on the test environment's credential state.
    // In CI (no credential stored), the "not found" branch fires.
    // All three tests verify the returned tuple is non-empty and well-formed.

    #[test]
    fn test_error_hint_usage_limits_returns_non_empty_tuple() {
        let cfg = CshipConfig::default();
        let ctx = crate::context::Context::default();
        let (error, remediation) = error_hint_for("usage_limits", &ctx, &cfg);
        assert!(
            !error.is_empty(),
            "usage_limits error hint must be non-empty"
        );
        assert!(
            !remediation.is_empty(),
            "usage_limits remediation hint must be non-empty"
        );
    }

    #[test]
    fn test_error_hint_usage_limits_contains_usage_limits_in_error() {
        let cfg = CshipConfig::default();
        let ctx = crate::context::Context::default();
        let (error, _) = error_hint_for("usage_limits", &ctx, &cfg);
        assert!(
            error.contains("usage_limits"),
            "error should mention 'usage_limits', got: {error}"
        );
    }

    #[test]
    fn test_error_hint_usage_limits_matches_valid_branch() {
        // The exact branch depends on the environment's credential state.
        // Instead of vacuously skipping assertions, we always verify the
        // result matches ONE of the three valid branch patterns.
        let cfg = CshipConfig::default();
        let ctx = crate::context::Context::default();
        let (error, remediation) = error_hint_for("usage_limits", &ctx, &cfg);

        let is_no_credential = error.contains("no Claude Code credential found");
        let is_token_present = error.contains("credential present but API fetch failed");
        let is_malformed = error.contains("credential appears malformed");

        assert!(
            is_no_credential || is_token_present || is_malformed,
            "error must match one of the three hint branches, got: {error}"
        );
        // All branches include a re-authentication instruction.
        assert!(
            remediation.contains("login flow"),
            "remediation must include login flow instruction, got: {remediation}"
        );
    }

    fn stdin_only_cfg() -> CshipConfig {
        CshipConfig {
            usage_limits: Some(crate::config::UsageLimitsConfig {
                stdin_only: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// #210: with `stdin_only` the hint points at the missing stdin data for
    /// window tokens and at the flag itself for API-only tokens, never at the
    /// credential (which the render path doesn't read in this mode).
    #[test]
    fn test_error_hint_usage_limits_stdin_only() {
        let cfg = stdin_only_cfg();
        let ctx = crate::context::Context::default();
        for name in [
            "usage_limits",
            "cship.usage_limits.session",
            "usage_limits.five_hour",
            "usage_limits.weekly",
            "usage_limits.seven_day",
        ] {
            let (error, remediation) = error_hint_for(name, &ctx, &cfg);
            assert!(error.contains("no rate_limits value"), "{name}: {error}");
            assert!(remediation.contains("stdin_only"), "{name}: {remediation}");
        }
        for name in [
            "usage_limits.opus",
            "usage_limits.sonnet",
            "usage_limits.fable",
            "usage_limits.cowork",
            "usage_limits.oauth_apps",
            "usage_limits.per_model",
            "usage_limits.extra_usage",
        ] {
            let (error, remediation) = error_hint_for(name, &ctx, &cfg);
            assert!(error.contains("stdin_only turns off"), "{name}: {error}");
            assert!(remediation.contains("stdin_only"), "{name}: {remediation}");
        }
    }

    fn enterprise_usage(extra_enabled: bool) -> crate::usage_limits::UsageLimitsData {
        crate::usage_limits::UsageLimitsData {
            extra_usage_enabled: Some(extra_enabled),
            ..Default::default()
        }
    }

    #[test]
    fn test_usage_limits_hint_enterprise_no_extra_credits() {
        let (msg, hint) =
            usage_limits_hint_from_cache("usage_limits", Some(&enterprise_usage(false)));
        assert!(
            msg.contains("plan reports no usage windows or extra credits"),
            "unexpected msg: {msg}"
        );
        assert!(
            hint.contains("Claude Enterprise"),
            "unexpected hint: {hint}"
        );
    }

    #[test]
    fn test_usage_limits_hint_enterprise_with_extra_credits_is_not_blamed_on_plan() {
        // Extra credits are enabled, so the main token has something to show;
        // an empty render is a fetch problem, not a plan limitation.
        let (msg, _) = usage_limits_hint_from_cache("usage_limits", Some(&enterprise_usage(true)));
        assert!(msg.contains("API fetch failed"), "unexpected msg: {msg}");
    }

    #[test]
    fn test_five_hour_subtoken_hint_when_account_has_no_five_hour_window() {
        let data = crate::usage_limits::UsageLimitsData {
            seven_day_pct: 33.0,
            seven_day_resets_at: "2099-01-01T00:00:00Z".into(),
            five_hour_absent: true,
            ..Default::default()
        };
        for top in ["usage_limits.session", "usage_limits.five_hour"] {
            let (msg, hint) = usage_limits_hint_from_cache(top, Some(&data));
            assert!(msg.contains("no 5-hour usage window"), "{top}: {msg}");
            assert!(hint.contains("usage_limits.weekly"), "{top}: {hint}");
            assert!(!hint.contains("Re-authenticate"), "{top}: {hint}");
        }
        // Tokens that should have rendered still get the fetch-failed hint.
        for top in ["usage_limits", "usage_limits.weekly"] {
            let (msg, _) = usage_limits_hint_from_cache(top, Some(&data));
            assert!(msg.contains("API fetch failed"), "{top}: {msg}");
        }
        // Enterprise (no 5h and no 7d) keeps its own hint for the 5h sub-token.
        let enterprise = crate::usage_limits::UsageLimitsData {
            five_hour_absent: true,
            seven_day_absent: true,
            ..Default::default()
        };
        for top in ["usage_limits.session", "usage_limits.weekly"] {
            let (msg, _) = usage_limits_hint_from_cache(top, Some(&enterprise));
            assert!(msg.contains("unavailable on this plan"), "{top}: {msg}");
        }
        // 7d sub-token on an account that reports a 5h window but no 7d one.
        let no_weekly = crate::usage_limits::UsageLimitsData {
            five_hour_pct: 12.0,
            seven_day_absent: true,
            ..Default::default()
        };
        for top in ["usage_limits.weekly", "usage_limits.seven_day"] {
            let (msg, hint) = usage_limits_hint_from_cache(top, Some(&no_weekly));
            assert!(msg.contains("no 7-day usage window"), "{top}: {msg}");
            assert!(hint.contains("usage_limits.session"), "{top}: {hint}");
        }
        // No cache at all: fetch-failed hint.
        let (msg, _) = usage_limits_hint_from_cache("usage_limits.session", None);
        assert!(msg.contains("API fetch failed"), "{msg}");
    }

    #[test]
    fn test_usage_limits_hint_enterprise_plan_specific_subtokens() {
        for top in [
            "usage_limits.per_model",
            "usage_limits.opus",
            "usage_limits.sonnet",
            "usage_limits.fable",
            "usage_limits.cowork",
            "usage_limits.oauth_apps",
            "usage_limits.five_hour",
            "usage_limits.seven_day",
            "usage_limits.session",
            "usage_limits.weekly",
        ] {
            let (msg, hint) = usage_limits_hint_from_cache(top, Some(&enterprise_usage(true)));
            assert!(
                msg.contains("unavailable on this plan"),
                "{top}: unexpected msg: {msg}"
            );
            assert!(
                hint.contains("monthly credits"),
                "{top}: unexpected hint: {hint}"
            );
        }
    }

    #[test]
    fn test_fable_hint_when_account_has_no_fable_limit() {
        let mut data = crate::usage_limits::UsageLimitsData {
            seven_day_pct: 20.0,
            ..Default::default()
        };
        let (msg, hint) = usage_limits_hint_from_cache("usage_limits.fable", Some(&data));
        assert!(msg.contains("no weekly Fable limit"), "{msg}");
        assert!(!hint.contains("Re-authenticate"), "{hint}");
        data.model_weekly_limits.insert(
            "fable".into(),
            crate::usage_limits::ModelWeeklyLimit {
                pct: 18.4,
                resets_at: None,
            },
        );
        let (msg, _) = usage_limits_hint_from_cache("usage_limits.fable", Some(&data));
        assert!(msg.contains("API fetch failed"), "{msg}");
    }

    #[test]
    fn test_usage_limits_hint_standard_plan_or_no_data_is_fetch_failure() {
        let standard = crate::usage_limits::UsageLimitsData {
            five_hour_pct: 10.0,
            ..Default::default()
        };
        for cached in [None, Some(&standard)] {
            let (msg, _) = usage_limits_hint_from_cache("usage_limits.opus", cached);
            assert!(msg.contains("API fetch failed"), "unexpected msg: {msg}");
        }
    }

    /// Both `CSHIP_ACCOUNT` cases live in one test: `set_var` is process-global,
    /// so two tests mutating it run concurrently on cargo's worker threads and
    /// clobber each other (this raced on Windows CI). One test = sequential.
    /// ponytail: unsafe because `std::env::set_var` is process-global; scoped
    /// tightly around the two `error_hint_for` calls that need it.
    #[test]
    fn test_error_hint_account_env_var_cases() {
        let ctx = crate::context::Context::default();
        let cfg = crate::config::CshipConfig::default();

        // Set-but-unparseable CSHIP_ACCOUNT is named as the root cause.
        unsafe {
            std::env::set_var("CSHIP_ACCOUNT", "{not json");
        }
        let (error, remediation) = error_hint_for("account", &ctx, &cfg);
        assert!(
            error.contains("CSHIP_ACCOUNT"),
            "expected CSHIP_ACCOUNT named as the cause, got: {error}"
        );
        assert!(
            remediation.contains("CSHIP_ACCOUNT"),
            "expected remediation to mention CSHIP_ACCOUNT, got: {remediation}"
        );

        // Empty CSHIP_ACCOUNT must not trigger the malformed-env hint; it
        // falls through to the normal credential probe.
        unsafe {
            std::env::set_var("CSHIP_ACCOUNT", "   ");
        }
        let (error, _) = error_hint_for("account", &ctx, &cfg);
        unsafe {
            std::env::remove_var("CSHIP_ACCOUNT");
        }
        assert!(
            !error.contains("CSHIP_ACCOUNT"),
            "empty CSHIP_ACCOUNT should not be reported as malformed, got: {error}"
        );
    }
}
