use schemars::JsonSchema;
use serde::Deserialize;

/// Root configuration for CShip, loaded from the `[cship]` section of `starship.toml`.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct CshipConfig {
    /// `lines` array — each element is a format string for one statusline row.
    /// Example: `["$cship.model $git_branch", "$cship.cost"]`
    pub lines: Option<Vec<String>>,
    /// Starship-compatible top-level format string. Split on `$line_break` to produce
    /// multiple rows. Takes priority over `lines` when both are set.
    pub format: Option<String>,
    /// Configuration for the `[cship.model]` section.
    pub model: Option<ModelConfig>,
    pub cost: Option<CostConfig>,
    pub context_bar: Option<ContextBarConfig>,
    pub context_window: Option<ContextWindowConfig>,
    pub vim: Option<VimConfig>,
    pub agent: Option<AgentConfig>,
    pub effort: Option<EffortConfig>,
    /// Configuration for the `[cship.cycle_mode]` section.
    pub cycle_mode: Option<CycleModeConfig>,
    pub session: Option<SessionConfig>,
    pub workspace: Option<WorkspaceConfig>,
    /// Configuration for the `[cship.git_branch]` section.
    pub git_branch: Option<GitBranchConfig>,
    pub usage_limits: Option<UsageLimitsConfig>,
    pub peak_usage: Option<PeakUsageConfig>,
    pub starship_prompt: Option<StarshipPromptConfig>,
    /// Configuration for the `$omp_prompt` token (`[cship.omp_prompt]`).
    pub omp_prompt: Option<OmpPromptConfig>,
    pub account: Option<AccountConfig>,
    /// Configuration for the `[cship.compactions]` section.
    pub compactions: Option<CompactionsConfig>,
    /// Configuration for the `$fill` layout token (`[cship.fill]`).
    pub fill: Option<FillConfig>,
    /// Fallback terminal width (columns) used by `$fill` when auto-detection
    /// fails (e.g. Windows, or the web/desktop app). Auto-detection from the
    /// controlling terminal takes priority when available; this is the next
    /// fallback before the built-in default of 80.
    pub width: Option<u16>,
    /// Columns Claude Code reserves around the statusline, subtracted from the
    /// detected/configured terminal width to get the usable `$fill` width.
    /// Defaults to 3 (≈2 on the left, 1 on the right).
    pub width_offset: Option<u16>,
}

/// Configuration for the `$fill` layout token (`[cship.fill]`).
///
/// Mirrors Starship's `[fill]` module: `$fill` expands to fill the remaining
/// horizontal space with `symbol`. Multiple `$fill` tokens on one line split the
/// space evenly, so the content after the last `$fill` is right-aligned.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct FillConfig {
    /// Character used to fill the gap. Defaults to `"."` (matching Starship).
    pub symbol: Option<String>,
    /// Style applied to the fill characters. Defaults to `"bold black"`.
    pub style: Option<String>,
    /// When `true`, the `$fill` token itself renders as nothing. Any literal
    /// spaces written around it in the format string still remain.
    pub disabled: Option<bool>,
}

/// Per-module config fields shared by all native CShip modules.
/// These map to `[cship.model]` in `starship.toml`.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct ModelConfig {
    pub style: Option<String>,
    pub symbol: Option<String>,
    pub disabled: Option<bool>,
    /// When `true`, prepends the module name as a label.
    pub label: Option<bool>,
    pub format: Option<String>,
    pub haiku_style: Option<String>,
    pub sonnet_style: Option<String>,
    pub opus_style: Option<String>,
    /// Generic per-family styles, keyed by substring to match against `model.id`
    /// (fallback: `display_name`). Lets users style new model families (e.g. `fable`)
    /// without a cship code change.
    pub family_style: Option<std::collections::HashMap<String, String>>,
}

/// Configuration for `[cship.cost]` — convenience alias for total cost display.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct CostConfig {
    pub style: Option<String>,
    pub symbol: Option<String>,
    pub disabled: Option<bool>,
    /// Reserved — not yet rendered; included for config schema consistency with other modules.
    pub label: Option<String>,
    pub warn_threshold: Option<f64>,
    pub warn_style: Option<String>,
    pub critical_threshold: Option<f64>,
    pub critical_style: Option<String>,
    pub format: Option<String>,
    /// Currency symbol to display instead of `$`. Defaults to `$`.
    /// Example: `"£"` or `"€"`.
    pub currency_symbol: Option<String>,
    /// Multiplier applied to `total_cost_usd` before display. Defaults to `1.0` (no conversion).
    /// Note: `warn_threshold` and `critical_threshold` are compared against the converted value
    /// (`total_cost_usd * conversion_rate`) — configure them in your display currency.
    /// Should be positive; non-positive values are accepted but produce undefined threshold behavior.
    pub conversion_rate: Option<f64>,
    // Sub-field per-display configs (map to [cship.cost.total_cost_usd] etc.)
    pub total_cost_usd: Option<SubfieldConfig>,
    /// `total_duration` is an accepted alias — the rendered value is human-readable, not raw ms.
    /// Define one or the other in TOML; if both are present, serde uses the last-parsed one.
    #[serde(alias = "total_duration")]
    pub total_duration_ms: Option<SubfieldConfig>,
    /// `total_api_duration` is an accepted alias — same rationale as `total_duration`.
    #[serde(alias = "total_api_duration")]
    pub total_api_duration_ms: Option<SubfieldConfig>,
    pub total_lines_added: Option<SubfieldConfig>,
    pub total_lines_removed: Option<SubfieldConfig>,
}

/// Unified configuration for individual sub-field modules
/// (e.g. `[cship.cost.total_cost_usd]`, `[cship.context_window.used_percentage]`).
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct SubfieldConfig {
    pub style: Option<String>,
    pub symbol: Option<String>,
    pub disabled: Option<bool>,
    pub warn_threshold: Option<f64>,
    pub warn_style: Option<String>,
    pub critical_threshold: Option<f64>,
    pub critical_style: Option<String>,
    /// Module format string (`$value`, `$symbol`, `[...]($style)`).
    /// For `[cship.context_window.used_tokens]` it also accepts the `{pct}`, `{used}`
    /// and `{size}` placeholders (`{used}`/`{size}` in thousands, e.g. `"{used}k"`);
    /// a format there with neither `$` variables nor `[...](style)` spans is styled
    /// as a whole like the default.
    pub format: Option<String>,
    /// When `true`, fires threshold styles when value is BELOW the threshold.
    /// Use for decreasing-health indicators like `remaining_percentage` (low = bad).
    ///
    /// **Threshold resolution when `invert_threshold = true`:**
    /// - `warn_threshold`, `warn_style`, `critical_threshold`, and `critical_style` are resolved
    ///   from **this sub-field config only** — parent [`ContextWindowConfig`] values are NOT
    ///   inherited. Rationale: parent thresholds live in the non-inverted domain (high = bad),
    ///   while this sub-field treats low as bad. Inheriting parent thresholds would invert the
    ///   semantics incorrectly.
    /// - Base `style` **still falls back to the parent** [`ContextWindowConfig`]`.style` when not
    ///   set on the sub-field. The style fallback is domain-independent and safe to inherit.
    pub invert_threshold: Option<bool>,
}

/// Backwards-compatible type aliases (used by test code).
#[cfg(test)]
pub type CostSubfieldConfig = SubfieldConfig;
#[cfg(test)]
pub type ContextWindowSubfieldConfig = SubfieldConfig;

/// Trait for uniform access to style/threshold fields shared by config types.
/// Used by `render_styled_value()` to resolve sub-field → parent fallback.
///
/// `format_str()` and `symbol_str()` default to `None`. Only parent configs
/// whose sub-fields should inherit format/symbol (i.e., `ContextWindowConfig`)
/// override these.
pub trait HasThresholdStyle {
    fn style(&self) -> Option<&str>;
    fn warn_threshold(&self) -> Option<f64>;
    fn warn_style(&self) -> Option<&str>;
    fn critical_threshold(&self) -> Option<f64>;
    fn critical_style(&self) -> Option<&str>;
    fn format_str(&self) -> Option<&str> {
        None
    }
    fn symbol_str(&self) -> Option<&str> {
        None
    }
}

#[allow(unused_macros)]
macro_rules! impl_has_threshold_style {
    ($t:ty) => {
        impl HasThresholdStyle for $t {
            fn style(&self) -> Option<&str> {
                self.style.as_deref()
            }
            fn warn_threshold(&self) -> Option<f64> {
                self.warn_threshold
            }
            fn warn_style(&self) -> Option<&str> {
                self.warn_style.as_deref()
            }
            fn critical_threshold(&self) -> Option<f64> {
                self.critical_threshold
            }
            fn critical_style(&self) -> Option<&str> {
                self.critical_style.as_deref()
            }
        }
    };
}

/// Configuration for `[cship.context_bar]` — visual progress bar with thresholds.
/// Implemented in Story 2.2. Defined here so all Epic 2 config is available.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct ContextBarConfig {
    pub style: Option<String>,
    pub symbol: Option<String>,
    pub disabled: Option<bool>,
    pub label: Option<String>,
    pub warn_threshold: Option<f64>,
    pub warn_style: Option<String>,
    pub critical_threshold: Option<f64>,
    pub critical_style: Option<String>,
    pub width: Option<u32>,
    pub format: Option<String>,
    /// Style applied when rendering the bar at 0% due to absent context data.
    /// Example: `"dim"` to visually distinguish the empty state.
    pub empty_style: Option<String>,
    /// Character used for filled (used) slots. Defaults to `"█"`.
    /// Example: `"●"` for filled circles.
    pub filled_char: Option<String>,
    /// Character used for empty (unused) slots. Defaults to `"░"`.
    /// Example: `"○"` for hollow circles.
    pub empty_char: Option<String>,
    /// Text revealed one character per slot as the bar fills, in place of `filled_char`.
    /// The bar is as wide as the text, so `width` is ignored. Zero-width characters (such
    /// as combining accents) join the character before them, and the track keeps the
    /// text's display width, so the bar doesn't change width as it fills. Control
    /// characters are removed, and text with zero display width is ignored. Emoji made of
    /// several characters (skin tones, flags, joined emoji like 👨‍👩‍👦) aren't supported:
    /// they can reveal in pieces and shift the bar's width.
    /// Example: `"CONTEXT WINDOW"` renders `CONTEXT░░░░░░░ 50%` at 50%.
    pub filled_text: Option<String>,
    /// Percentage at which the bar is drawn full. Defaults to `100`; set it lower to
    /// finish the bar before Claude Code auto-compacts. It only rescales the bar:
    /// thresholds still compare the real percentage. Values that aren't a finite number
    /// above 0 are ignored, and values above 100 never fill the bar.
    pub full_at: Option<f64>,
    /// Style for the filled slots, in place of the threshold style. Setting this or
    /// `track_style` styles each part on its own, so the threshold style then covers
    /// only the percentage. Style the bar through these fields rather than in `format`:
    /// `$style` is left empty (`$symbol` takes the threshold style itself), and a style
    /// written directly in `format` stops where `$value` starts, so it reaches neither
    /// the bar nor text after it in the same span. A blank value counts as unset.
    /// Not used when context data is absent; `empty_style` covers that state.
    pub filled_style: Option<String>,
    /// Style for the empty slots (the track), in place of the threshold style.
    /// See `filled_style`.
    pub track_style: Option<String>,
}

/// Configuration for `[cship.context_window]` sub-field modules.
/// Implemented in Story 2.2. Defined here so all Epic 2 config is available.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct ContextWindowConfig {
    pub style: Option<String>,
    pub symbol: Option<String>,
    pub disabled: Option<bool>,
    pub label: Option<String>,
    pub warn_threshold: Option<f64>,
    pub warn_style: Option<String>,
    pub critical_threshold: Option<f64>,
    pub critical_style: Option<String>,
    pub format: Option<String>,
    // Per-sub-field configs (map to [cship.context_window.used_percentage] etc.)
    pub used_percentage: Option<SubfieldConfig>,
    pub remaining_percentage: Option<SubfieldConfig>,
    pub size: Option<SubfieldConfig>,
    pub total_input_tokens: Option<SubfieldConfig>,
    pub total_output_tokens: Option<SubfieldConfig>,
    pub current_usage_input_tokens: Option<SubfieldConfig>,
    pub current_usage_output_tokens: Option<SubfieldConfig>,
    pub current_usage_cache_creation_input_tokens: Option<SubfieldConfig>,
    pub current_usage_cache_read_input_tokens: Option<SubfieldConfig>,
    pub used_tokens: Option<SubfieldConfig>,
}

impl HasThresholdStyle for ContextWindowConfig {
    fn style(&self) -> Option<&str> {
        self.style.as_deref()
    }
    fn warn_threshold(&self) -> Option<f64> {
        self.warn_threshold
    }
    fn warn_style(&self) -> Option<&str> {
        self.warn_style.as_deref()
    }
    fn critical_threshold(&self) -> Option<f64> {
        self.critical_threshold
    }
    fn critical_style(&self) -> Option<&str> {
        self.critical_style.as_deref()
    }
    fn format_str(&self) -> Option<&str> {
        self.format.as_deref()
    }
    fn symbol_str(&self) -> Option<&str> {
        self.symbol.as_deref()
    }
}

/// Configuration for `[cship.vim]` — vim mode display.
/// Implemented in Story 2.3. Defined here so all Epic 2 config is available.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct VimConfig {
    pub style: Option<String>,
    pub symbol: Option<String>,
    pub disabled: Option<bool>,
    pub label: Option<String>,
    pub normal_style: Option<String>,
    pub insert_style: Option<String>,
    pub format: Option<String>,
}

/// Configuration for `[cship.agent]` — agent name display.
/// Implemented in Story 2.3. Defined here so all Epic 2 config is available.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct AgentConfig {
    pub style: Option<String>,
    pub symbol: Option<String>,
    pub disabled: Option<bool>,
    pub label: Option<String>,
    pub format: Option<String>,
}

/// Configuration for `[cship.effort]` — reasoning effort level display.
///
/// Per-level styles (`low_style`, `medium_style`, …) are matched against the
/// effort level (`low`/`medium`/`high`/`xhigh`/`max`); each falls back to the
/// base `style` when unset, mirroring `[cship.model]`'s per-family styles.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct EffortConfig {
    pub style: Option<String>,
    pub symbol: Option<String>,
    pub disabled: Option<bool>,
    pub label: Option<String>,
    pub format: Option<String>,
    pub low_style: Option<String>,
    pub medium_style: Option<String>,
    pub high_style: Option<String>,
    pub xhigh_style: Option<String>,
    pub max_style: Option<String>,
}

/// Configuration for `[cship.cycle_mode]`: the agent's active mode, from the
/// top-level `cycle_mode` field Antigravity CLI sends.
///
/// Per-mode styles (`plan_style`, `auto_style`, `accept_edits_style`) are matched
/// against the mode. When a per-mode style is unset, the base `style` is used,
/// and when that is unset too, the mode's built-in default color.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct CycleModeConfig {
    pub style: Option<String>,
    pub symbol: Option<String>,
    pub disabled: Option<bool>,
    pub format: Option<String>,
    /// Style for `plan` mode. Defaults to `"bold cyan"`.
    pub plan_style: Option<String>,
    /// Style for `auto` mode. Defaults to `"bold yellow"`.
    pub auto_style: Option<String>,
    /// Style for `accept-edits` mode. Defaults to `"bold purple"`.
    pub accept_edits_style: Option<String>,
}

/// Configuration for session identity modules (cwd, session_id, transcript_path, etc.).
/// Implemented in Story 2.4. Defined here so all Epic 2 config is available.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct SessionConfig {
    pub style: Option<String>,
    pub symbol: Option<String>,
    pub disabled: Option<bool>,
    pub label: Option<String>,
    pub format: Option<String>,
}

/// Configuration for workspace modules (workspace.current_dir, workspace.project_dir).
/// Implemented in Story 2.4. Defined here so all Epic 2 config is available.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct WorkspaceConfig {
    pub style: Option<String>,
    pub symbol: Option<String>,
    pub disabled: Option<bool>,
    pub label: Option<String>,
    pub format: Option<String>,
}

/// Configuration for `[cship.git_branch]`: the git branch of the session's
/// working directory, read from `.git/HEAD` without running `git`.
///
/// The key names match Starship's `[git_branch]`, so its settings carry over.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct GitBranchConfig {
    /// When `true`, the module renders nothing.
    pub disabled: Option<bool>,
    /// Style for `$style`. Defaults to `"bold purple"`.
    pub style: Option<String>,
    /// Text for `$symbol`. Defaults to `"⎇ "`.
    pub symbol: Option<String>,
    /// Format for a branch. `$branch` is the branch name. Defaults to
    /// `"[$symbol$branch]($style)"`.
    pub format: Option<String>,
    /// Format for a detached HEAD. `$branch` is the first 7 characters of the
    /// commit hash. Defaults to `"[$symbol@$branch]($style)"`.
    pub detached_format: Option<String>,
    /// Longest branch name shown, in characters. A longer name is cut and ends
    /// with `truncation_symbol`. Unset or `0` shows the whole name.
    pub truncation_length: Option<usize>,
    /// Text added to a truncated branch name. Defaults to `"…"`.
    pub truncation_symbol: Option<String>,
}

/// Configuration for `[cship.usage_limits]`.
/// Story 5.1 defines the struct; Stories 5.2 and 5.3 implement the render logic.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct UsageLimitsConfig {
    pub disabled: Option<bool>,
    pub style: Option<String>,
    pub warn_threshold: Option<f64>,
    pub warn_style: Option<String>,
    pub critical_threshold: Option<f64>,
    pub critical_style: Option<String>,
    /// Requested OAuth usage refresh interval, in seconds. Default: 60.
    /// This is shared across every concurrent cship process using the same
    /// Claude config directory
    /// (via a cross-process coordinator), so running more sessions does not
    /// multiply API calls. Increase to poll the API less often; decrease to
    /// poll more often.
    pub ttl: Option<u64>,
    /// When `true`, render only the 5h/7d values Claude Code sends in the
    /// session JSON (`rate_limits`): cship never reads the OAuth credential
    /// and never calls the usage API for this module. Per-model breakdowns
    /// and extra usage come only from the API, so their tokens and sections
    /// render nothing in this mode. Default: `false`.
    pub stdin_only: Option<bool>,
    /// Reserved — not yet rendered. Use `five_hour_format`, `seven_day_format`,
    /// and `separator` for per-section format control.
    pub format: Option<String>,
    pub five_hour_format: Option<String>,
    pub seven_day_format: Option<String>,
    pub separator: Option<String>,
    /// When `true`, `$cship.usage_limits` appends per-model breakdowns (opus, sonnet,
    /// cowork, oauth_apps) to the default `5h | 7d` output. The extra-usage section
    /// renders unconditionally whenever the account has extra-usage data enabled.
    /// Defaults to `false` to preserve the pre-7.2 output shape `"5h: X% | 7d: X%"`.
    /// Users who want the richer output set `show_per_model = true`, or reference the
    /// dedicated tokens (`$cship.usage_limits.opus`, `.sonnet`, etc.) directly — those
    /// tokens always render regardless of this flag.
    pub show_per_model: Option<bool>,
    /// Format string for extra usage display. Shown when extra_usage.is_enabled is true.
    /// Placeholders: {active}, {pct}, {used}, {limit}, {remaining_credits}
    /// `{pct}` is the integer percentage of extra-usage budget consumed; `{used}`,
    /// `{limit}`, and `{remaining_credits}` render as dollar amounts with two
    /// decimal places (the API reports cents; cship divides by 100 for display).
    /// `{remaining_credits}` is named distinctly from the percentage-based `{remaining}`
    /// used in other format strings to avoid silent misinterpretation.
    /// Default: "{active} extra: {pct}% (${used}/${limit})"
    pub extra_usage_format: Option<String>,
    /// Format string for 7-day Opus breakdown. Shown when API returns non-null data.
    /// Placeholders: {pct}, {reset}, {remaining}, {pace}
    /// Default: "opus {pct}%"
    pub opus_format: Option<String>,
    /// Format string for 7-day Sonnet breakdown.
    /// Placeholders: {pct}, {reset}, {remaining}, {pace}
    /// Default: "sonnet {pct}%"
    pub sonnet_format: Option<String>,
    /// Format string for 7-day Cowork breakdown.
    /// Placeholders: {pct}, {reset}, {remaining}, {pace}
    /// Default: "cowork {pct}%"
    pub cowork_format: Option<String>,
    /// Format string for 7-day OAuth apps breakdown.
    /// Placeholders: {pct}, {reset}, {remaining}, {pace}
    /// Default: "oauth {pct}%"
    pub oauth_apps_format: Option<String>,
    /// Format string for the Fable weekly limit (`$cship.usage_limits.fable`).
    /// Shown when the usage API's `limits` list has a Fable-scoped weekly entry.
    /// Placeholders: {pct}, {reset}, {reset_at}, {remaining}, {pace}
    /// Default: "fable {pct}%"
    pub fable_format: Option<String>,
    /// Format strings for model-scoped weekly limits, keyed by the model's key:
    /// its display name lowercased, with spaces as `_` (e.g. `fable`, `opus_5`).
    /// Used by `$cship.usage_limits.model.<key>` and by the per-model breakdown.
    /// `fable_format`, when set, takes precedence for `fable`.
    /// Placeholders: {pct}, {reset}, {reset_at}, {remaining}, {pace}
    /// Default for each: "<key> {pct}%"
    pub model_formats: Option<std::collections::HashMap<String, String>>,
    /// Width (in characters) of the `{bar}` placeholder available in
    /// `five_hour_format` / `seven_day_format` and the per-period tokens
    /// (`$cship.usage_limits.session`/`.weekly`, a.k.a. `.five_hour`/`.seven_day`).
    /// Default: 10.
    pub bar_width: Option<u32>,
    /// Filled character for the `{bar}` placeholder. Default: "█".
    pub bar_filled_char: Option<String>,
    /// Empty character for the `{bar}` placeholder. Default: "░".
    pub bar_empty_char: Option<String>,
}

/// Configuration for `[cship.peak_usage]` — peak-time indicator.
/// Shows when Anthropic's peak-time rate limiting is likely active
/// based on current time relative to US Pacific business hours.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct PeakUsageConfig {
    pub disabled: Option<bool>,
    pub symbol: Option<String>,
    pub style: Option<String>,
    pub format: Option<String>,
    /// Start of peak window in US Pacific time (0–23). Default: 7.
    pub start_hour: Option<u32>,
    /// End of peak window in US Pacific time, exclusive (0–24). Default: 17.
    /// Use 24 to mean "through end of day" (e.g., `start_hour = 0, end_hour = 24` = all day).
    pub end_hour: Option<u32>,
}

/// Configuration for `[cship.compactions]`: number of context compactions in the
/// current session, counted from the transcript JSONL at `transcript_path`.
///
/// ## Format placeholders
/// - `{total}`: all compactions (unique `compact_boundary` entries)
/// - `{auto}`: compactions Claude Code triggered automatically
/// - `{manual}`: compactions started with `/compact`
///
/// A `format` with neither `$` variables nor `[...](style)` spans is prefixed with
/// `symbol` and styled as a whole (threshold styles included). A format that uses
/// `$value`, `$symbol` or `[...]($style)` follows the module format syntax, with
/// `$value` = `{total}`.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct CompactionsConfig {
    pub disabled: Option<bool>,
    pub style: Option<String>,
    /// Prefix symbol. Default: `"↻ "`.
    pub symbol: Option<String>,
    /// Format string. Default: `"{total}"`.
    pub format: Option<String>,
    /// Threshold styles compare against the rendered count (`total` for
    /// `$cship.compactions`, the auto or manual count for the sub-tokens).
    pub warn_threshold: Option<f64>,
    pub warn_style: Option<String>,
    pub critical_threshold: Option<f64>,
    pub critical_style: Option<String>,
    /// Render the module when the count is 0. Default: `false` (hidden until
    /// the first compaction).
    pub show_zero: Option<bool>,
    /// `[cship.compactions.auto]`: overrides for `$cship.compactions.auto`.
    pub auto: Option<SubfieldConfig>,
    /// `[cship.compactions.manual]`: overrides for `$cship.compactions.manual`.
    pub manual: Option<SubfieldConfig>,
}

impl HasThresholdStyle for CompactionsConfig {
    fn style(&self) -> Option<&str> {
        self.style.as_deref()
    }
    fn warn_threshold(&self) -> Option<f64> {
        self.warn_threshold
    }
    fn warn_style(&self) -> Option<&str> {
        self.warn_style.as_deref()
    }
    fn critical_threshold(&self) -> Option<f64> {
        self.critical_threshold
    }
    fn critical_style(&self) -> Option<&str> {
        self.critical_style.as_deref()
    }
    fn symbol_str(&self) -> Option<&str> {
        self.symbol.as_deref()
    }
}

/// Configuration for `[cship.starship_prompt]` — renders full starship prompt as a token.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct StarshipPromptConfig {
    pub disabled: Option<bool>,
}

/// Configuration for `[cship.omp_prompt]`, which renders the full Oh My Posh prompt as a token.
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct OmpPromptConfig {
    /// Set to `true` to hide `$omp_prompt` silently.
    pub disabled: Option<bool>,
    /// Oh My Posh config file passed as `--config` (a path, `~/` expanded, or a URL).
    /// When unset, `$POSH_THEME` is used if set, otherwise Oh My Posh's default theme.
    pub config: Option<String>,
    /// Keep the last line of a multi-line prompt, where the shell cursor sits and
    /// the prompt symbol usually is. Defaults to `false` (the line is dropped).
    pub keep_input_line: Option<bool>,
}

/// Configuration for `[cship.account]` — displays the currently authenticated Anthropic account.
///
/// Sources account + organization metadata from the `/api/oauth/profile` endpoint so users
/// can see whether they're on their work or personal Claude account at a glance. Opt-in
/// label mapping lets users hide raw org names / emails behind friendly labels.
///
/// ## Format placeholders
/// - `{label}` — resolved user label (from `labels` map, keyed by organization name).
///   Falls back to `{organization}` when no mapping matches.
/// - `{organization}` — raw organization `name` from the API (e.g. `"Fulcrum Genomics"`).
/// - `{display_name}` — account `display_name` (e.g. `"Nils"`).
/// - `{email}` — account `email` (PII; opt in explicitly).
/// - `{tier}` — organization `rate_limit_tier` (e.g. `"default_claude_max_5x"`).
/// - `{type}` — organization `organization_type` (e.g. `"claude_team"`, `"personal"`).
#[derive(Debug, Deserialize, Default, JsonSchema)]
pub struct AccountConfig {
    pub style: Option<String>,
    pub symbol: Option<String>,
    pub disabled: Option<bool>,
    pub format: Option<String>,
    /// Cache TTL in seconds. Default: 86400 (24 hours). Profile data rarely changes.
    pub ttl: Option<u64>,
    /// Opt-in mapping from raw organization name → user-friendly label.
    /// Example: `{ "Fulcrum Genomics" = "work", "Personal Workspace" = "personal" }`
    /// When a rendered value uses `{label}` and this map is absent or doesn't contain
    /// the organization, the raw organization name is used instead.
    pub labels: Option<std::collections::BTreeMap<String, String>>,
}

/// Result of a config load operation — includes the loaded config and its source.
pub struct ConfigLoadResult {
    pub config: CshipConfig,
    pub source: ConfigSource,
}

/// Describes where the config was loaded from.
pub enum ConfigSource {
    ProjectLocal(std::path::PathBuf),
    Global(std::path::PathBuf),
    Override(std::path::PathBuf),
    /// Config loaded from a dedicated `cship.toml` file.
    /// Supports both canonical `[cship]` section format and legacy wrapper-free format.
    DedicatedFile(std::path::PathBuf),
    Default,
}

impl std::fmt::Display for ConfigSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigSource::ProjectLocal(p) | ConfigSource::Global(p) | ConfigSource::Override(p) => {
                write!(f, "{}", p.display())
            }
            ConfigSource::DedicatedFile(p) => write!(f, "{} (cship.toml)", p.display()),
            ConfigSource::Default => write!(f, "(default — no config file found)"),
        }
    }
}

/// Discover and load config, returning both the config and where it was loaded from.
/// Used by `explain.rs` to show the user which config was loaded.
/// Implements the same discovery chain as `discover_and_load` (AC1).
pub fn load_with_source(
    override_path: Option<&std::path::Path>,
    workspace_dir: Option<&str>,
) -> ConfigLoadResult {
    // Step 1: --config flag override
    if let Some(path) = override_path {
        let config = load_override(path).unwrap_or_else(|e| {
            tracing::warn!("cship: failed to load config from {}: {e}", path.display());
            CshipConfig::default()
        });
        return ConfigLoadResult {
            config,
            source: if path.file_name().map(|n| n == "cship.toml").unwrap_or(false) {
                ConfigSource::DedicatedFile(path.to_path_buf())
            } else {
                ConfigSource::Override(path.to_path_buf())
            },
        };
    }

    // Step 2: Walk up from workspace_dir — check cship.toml before starship.toml
    if let Some(dir) = workspace_dir {
        let mut current = std::path::Path::new(dir);
        loop {
            let cship_candidate = current.join("cship.toml");
            if cship_candidate.exists() {
                let config = load_cship_toml(&cship_candidate).unwrap_or_else(|e| {
                    tracing::warn!("cship: failed to load dedicated config: {e}");
                    CshipConfig::default()
                });
                return ConfigLoadResult {
                    config,
                    source: ConfigSource::DedicatedFile(cship_candidate),
                };
            }
            let candidate = current.join("starship.toml");
            if candidate.exists() {
                let config = load_from_path(&candidate).unwrap_or_else(|e| {
                    tracing::warn!("cship: failed to load project-local config: {e}");
                    CshipConfig::default()
                });
                return ConfigLoadResult {
                    config,
                    source: ConfigSource::ProjectLocal(candidate),
                };
            }
            match current.parent() {
                Some(parent) => current = parent,
                None => break,
            }
        }
    }

    // Step 3: Global fallback — check ~/.config/cship.toml before ~/.config/starship.toml
    if let Some(home) = crate::platform::home_dir() {
        let cship_global = home.join(".config").join("cship.toml");
        if cship_global.exists() {
            let config = load_cship_toml(&cship_global).unwrap_or_else(|e| {
                tracing::warn!("cship: failed to load global dedicated config: {e}");
                CshipConfig::default()
            });
            return ConfigLoadResult {
                config,
                source: ConfigSource::DedicatedFile(cship_global),
            };
        }
        let global = home.join(".config").join("starship.toml");
        if global.exists() {
            let config = load_from_path(&global).unwrap_or_else(|e| {
                tracing::warn!("cship: failed to load global config: {e}");
                CshipConfig::default()
            });
            return ConfigLoadResult {
                config,
                source: ConfigSource::Global(global),
            };
        }
    }

    // Step 4: No config found — use defaults
    tracing::debug!("no config file found; using default CshipConfig");
    ConfigLoadResult {
        config: CshipConfig::default(),
        source: ConfigSource::Default,
    }
}

/// Private wrapper so `toml::from_str` can extract `[cship]` sections
/// from a full `starship.toml` that contains many other sections.
/// Serde silently ignores all non-`cship` top-level keys.
///
/// Also doubles as the root of the published JSON Schema (`schema_json()`) — the
/// `schemars` title/description below describe that public artifact, not this
/// internal wrapper.
#[derive(Debug, Deserialize, Default, JsonSchema)]
#[schemars(
    title = "cship config schema",
    description = "Schema for the `[cship]` section of starship.toml / cship.toml. See https://cship.dev/configuration for field docs."
)]
struct StarshipToml {
    cship: Option<CshipConfig>,
}

/// Generate the JSON Schema for the `[cship]` config section, for editor
/// autocomplete/validation via `"$schema" = 'https://cship.dev/config-schema.json'`.
/// Published to `docs/public/config-schema.json` — see `cship config-schema`.
pub fn schema_json() -> String {
    let schema = schemars::schema_for!(StarshipToml);
    serde_json::to_string_pretty(&schema).expect("schema serializes to JSON")
}

/// Load `CshipConfig` from a `starship.toml`-format file at `path`.
/// Returns an error if the file cannot be read OR if the TOML is malformed.
/// Returns default `CshipConfig` if `[cship]` section is absent (not an error).
fn load_from_path(path: &std::path::Path) -> anyhow::Result<CshipConfig> {
    let content = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("cannot read config file {}: {e}", path.display()))?;
    let config = parse_starship_toml(&content)
        .map_err(|e| anyhow::anyhow!("malformed TOML in {}: {e}", path.display()))?;
    tracing::debug!("loaded config from {}", path.display());
    Ok(config)
}

/// Parse the text of a `starship.toml`: the `[cship]` section, or the default
/// config when the file has none. Other top-level sections are ignored.
pub fn parse_starship_toml(content: &str) -> Result<CshipConfig, toml::de::Error> {
    let wrapper: StarshipToml = toml::from_str(content)?;
    Ok(wrapper.cship.unwrap_or_default())
}

/// Load `CshipConfig` from a dedicated `cship.toml` file at `path`.
///
/// The canonical format uses a `[cship]` section header (parsed via `StarshipToml` wrapper).
/// Files without a `[cship]` header are treated as legacy wrapper-free format and parsed
/// directly as `CshipConfig` for backwards compatibility.
fn load_cship_toml(path: &std::path::Path) -> anyhow::Result<CshipConfig> {
    let content = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("cannot read config file {}: {e}", path.display()))?;
    let config = parse_cship_toml(&content)
        .map_err(|e| anyhow::anyhow!("malformed TOML in {}: {e}", path.display()))?;
    tracing::debug!("loaded config from {}", path.display());
    Ok(config)
}

/// Parse the text of a dedicated `cship.toml` file: a `[cship]` section, or the
/// legacy wrapper-free format. Shared by [`load_cship_toml`] and the embedded
/// presets (`cship preset`).
pub fn parse_cship_toml(content: &str) -> Result<CshipConfig, toml::de::Error> {
    let value: toml::Value = toml::from_str(content)?;
    if value.get("cship").is_some() {
        tracing::debug!("parsing cship.toml with [cship] section via wrapper");
        let wrapper: StarshipToml = toml::from_str(content)?;
        return Ok(wrapper.cship.unwrap_or_default());
    }
    tracing::debug!("parsing cship.toml in legacy wrapper-free format");
    toml::from_str(content)
}

/// Load `CshipConfig` from an explicit `--config` override path.
/// Routes to `load_cship_toml` if the filename is `cship.toml`, otherwise
/// uses the `StarshipToml` wrapper (standard starship.toml format).
fn load_override(path: &std::path::Path) -> anyhow::Result<CshipConfig> {
    if path.file_name().map(|n| n == "cship.toml").unwrap_or(false) {
        load_cship_toml(path)
    } else {
        load_from_path(path)
    }
}

/// Discover and load `CshipConfig` using the discovery chain.
///
/// Priority order:
/// 1. If `config_path` is `Some`, load that file directly (bypasses discovery).
/// 2. Walk up the directory tree from `workspace_dir`, checking `cship.toml` then `starship.toml`.
/// 3. Fall back to `$HOME/.config/cship.toml`, then `$HOME/.config/starship.toml`.
/// 4. If nothing found, return `CshipConfig::default()` without error.
///
/// Returns `Err` only if a file is found but fails to parse (malformed TOML or unreadable).
pub fn discover_and_load(
    workspace_dir: Option<&str>,
    config_path: Option<&str>,
) -> anyhow::Result<CshipConfig> {
    // Step 1: explicit override — propagate parse errors (caller handles exit)
    if let Some(path) = config_path {
        return load_override(std::path::Path::new(path));
    }
    // Steps 2–4: delegate to load_with_source (workspace walk-up → global → default)
    Ok(load_with_source(None, workspace_dir).config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const VALID_TOML: &str = include_str!("../tests/fixtures/sample_starship.toml");

    #[test]
    fn test_parse_valid_config() {
        let wrapper: StarshipToml = toml::from_str(VALID_TOML).unwrap();
        let cfg = wrapper.cship.unwrap();
        let lines = cfg.lines.as_ref().unwrap();
        assert!(!lines.is_empty(), "lines should be populated");
        let model = cfg.model.as_ref().unwrap();
        assert!(model.style.is_some(), "model.style should be present");
        assert_eq!(model.disabled, Some(false));
    }

    #[test]
    fn test_no_cship_section_returns_default() {
        let toml_without_cship = "[git_branch]\nstyle = \"bold green\"\n";
        let wrapper: StarshipToml = toml::from_str(toml_without_cship).unwrap();
        assert!(wrapper.cship.is_none());
        let cfg = wrapper.cship.unwrap_or_default();
        assert!(cfg.lines.is_none());
        assert!(cfg.model.is_none());
    }

    #[test]
    fn test_malformed_toml_returns_error() {
        let result: Result<StarshipToml, _> = toml::from_str("lines = [unclosed");
        assert!(result.is_err());
    }

    #[test]
    fn test_load_from_nonexistent_path_returns_error() {
        let result = load_from_path(std::path::Path::new("/nonexistent/path/starship.toml"));
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(
            msg.contains("cannot read config file"),
            "error message: {msg}"
        );
    }

    /// `ttl = 0` must not make config loading fail (that would blank the whole
    /// statusline); the usage_limits coordinator clamps it instead.
    #[test]
    fn test_ttl_zero_still_loads() {
        let dir = tempfile::tempdir().unwrap();
        let cship_path = dir.path().join("cship.toml");
        let mut f = std::fs::File::create(&cship_path).unwrap();
        writeln!(
            f,
            "[usage_limits]
ttl = 0"
        )
        .unwrap();

        let cfg = discover_and_load(None, cship_path.to_str()).unwrap();
        assert_eq!(cfg.usage_limits.and_then(|c| c.ttl), Some(0));
    }

    #[test]
    fn test_discover_config_override_bypasses_discovery() {
        // Write a temp toml file
        let dir = std::env::temp_dir();
        let path = dir.join("cship_test_override.toml");
        let mut f = std::fs::File::create(&path).unwrap();
        writeln!(f, "[cship]\nlines = [\"$cship.model\"]").unwrap();

        let cfg = discover_and_load(None, path.to_str()).unwrap();
        assert_eq!(cfg.lines.as_ref().unwrap()[0], "$cship.model");

        std::fs::remove_file(&path).ok();
    }

    // NOTE: "no config found → returns default" is NOT unit-tested here because it
    // depends on HOME env var. If the dev's ~/.config/starship.toml exists, the
    // global fallback fires and the test would fail. This scenario is covered by
    // the integration test `test_no_config_file_found_uses_default_and_exits_zero`
    // which uses a JSON fixture with a non-existent workspace path and does not
    // depend on env vars. Mutating HOME in unit tests is unsafe with parallel
    // test execution (Rust 2024 marks set_var as unsafe for this reason).

    #[test]
    fn test_discover_walks_up_directory_tree() {
        // Create a temp dir hierarchy: /tmp/cship_test_walk/subdir/
        // Put starship.toml in the parent, workspace_dir is subdir
        let parent = std::env::temp_dir().join("cship_test_walk");
        let subdir = parent.join("subdir");
        std::fs::create_dir_all(&subdir).unwrap();
        let toml_path = parent.join("starship.toml");
        let mut f = std::fs::File::create(&toml_path).unwrap();
        writeln!(f, "[cship]\nlines = [\"$cship.model\"]").unwrap();

        let cfg = discover_and_load(subdir.to_str(), None).unwrap();
        assert_eq!(cfg.lines.as_ref().unwrap()[0], "$cship.model");

        // cleanup
        std::fs::remove_dir_all(&parent).ok();
    }

    // --- Task 6: cship.toml discovery tests ---
    //
    // NOTE: AC#3 (~/.config/cship.toml global fallback) is not directly unit-tested.
    // The global path uses the same `load_cship_toml` function tested below, and
    // mutating HOME in parallel tests is unsafe (Rust 2024). The workspace walk-up
    // path (AC#4) exercises the same discovery+load logic.  AC#3 correctness is
    // verified by code review of `load_with_source` Step 3.

    #[test]
    fn test_cship_toml_takes_priority_over_starship_toml() {
        // AC#1: cship.toml in workspace dir is loaded instead of starship.toml
        let dir = tempfile::tempdir().unwrap();

        let cship_path = dir.path().join("cship.toml");
        let mut f = std::fs::File::create(&cship_path).unwrap();
        writeln!(f, "lines = [\"$cship.cost\"]").unwrap();

        let starship_path = dir.path().join("starship.toml");
        let mut g = std::fs::File::create(&starship_path).unwrap();
        writeln!(g, "[cship]\nlines = [\"$cship.model\"]").unwrap();

        let cfg = discover_and_load(dir.path().to_str(), None).unwrap();
        // Should load from cship.toml (cost), not starship.toml (model)
        assert_eq!(cfg.lines.as_ref().unwrap()[0], "$cship.cost");
    }

    #[test]
    fn test_cship_toml_absent_falls_through_to_starship_toml() {
        // AC#2: without cship.toml, existing starship.toml discovery is unchanged
        let dir = tempfile::tempdir().unwrap();

        let starship_path = dir.path().join("starship.toml");
        let mut f = std::fs::File::create(&starship_path).unwrap();
        writeln!(f, "[cship]\nlines = [\"$cship.model\"]").unwrap();

        let cfg = discover_and_load(dir.path().to_str(), None).unwrap();
        assert_eq!(cfg.lines.as_ref().unwrap()[0], "$cship.model");
    }

    #[test]
    fn test_cship_toml_walk_up_from_subdirectory() {
        // AC#4: cship.toml in parent directory is discovered via walk-up
        let parent = tempfile::tempdir().unwrap();
        let subdir = parent.path().join("child");
        std::fs::create_dir_all(&subdir).unwrap();

        let cship_path = parent.path().join("cship.toml");
        let mut f = std::fs::File::create(&cship_path).unwrap();
        writeln!(f, "lines = [\"$cship.workspace\"]").unwrap();

        let cfg = discover_and_load(subdir.to_str(), None).unwrap();
        assert_eq!(cfg.lines.as_ref().unwrap()[0], "$cship.workspace");
    }

    #[test]
    fn test_cship_toml_with_wrapper_section_still_parses() {
        // AC#5: canonical [cship] format is parsed correctly via StarshipToml wrapper
        let dir = tempfile::tempdir().unwrap();

        let cship_path = dir.path().join("cship.toml");
        let mut f = std::fs::File::create(&cship_path).unwrap();
        writeln!(f, "[cship]\nlines = [\"$cship.agent\"]").unwrap();

        let cfg = load_cship_toml(&cship_path).unwrap();
        // [cship] is the canonical format — config is extracted correctly
        assert_eq!(cfg.lines.as_ref().unwrap()[0], "$cship.agent");
    }

    #[test]
    fn test_cship_toml_canonical_format_loads_correctly() {
        // AC#5: cship.toml with [cship] header uses the primary (debug) path
        let dir = tempfile::tempdir().unwrap();

        let cship_path = dir.path().join("cship.toml");
        let mut f = std::fs::File::create(&cship_path).unwrap();
        writeln!(
            f,
            "[cship]\nlines = [\"$cship.model $cship.cost $cship.context_bar\"]"
        )
        .unwrap();

        // The warn path has been removed; canonical [cship] format loads successfully
        let cfg = load_cship_toml(&cship_path).unwrap();
        assert_eq!(
            cfg.lines.as_ref().unwrap()[0],
            "$cship.model $cship.cost $cship.context_bar"
        );
    }

    #[test]
    fn test_cship_toml_direct_cshipconfig_parsing() {
        // Legacy wrapper-free format (backwards compatible) — no [cship] section header
        let dir = tempfile::tempdir().unwrap();

        let cship_path = dir.path().join("cship.toml");
        let mut f = std::fs::File::create(&cship_path).unwrap();
        writeln!(
            f,
            "lines = [\"$cship.model\"]\n\n[model]\nstyle = \"bold green\""
        )
        .unwrap();

        let cfg = load_cship_toml(&cship_path).unwrap();
        assert_eq!(cfg.lines.as_ref().unwrap()[0], "$cship.model");
        assert_eq!(
            cfg.model.as_ref().unwrap().style.as_deref(),
            Some("bold green")
        );
    }

    #[test]
    fn test_dedicated_file_config_source_display() {
        // AC#6: DedicatedFile variant displays path with (cship.toml) annotation
        let path = std::path::PathBuf::from("/home/user/.config/cship.toml");
        let source = ConfigSource::DedicatedFile(path);
        let display = source.to_string();
        assert!(display.contains("cship.toml"), "display: {display}");
        assert!(
            display.contains("(cship.toml)"),
            "should have annotation: {display}"
        );
    }

    #[test]
    fn test_override_cship_toml_routes_correctly() {
        // AC#5: --config override pointing to cship.toml parses directly as CshipConfig
        let dir = tempfile::tempdir().unwrap();

        let cship_path = dir.path().join("cship.toml");
        let mut f = std::fs::File::create(&cship_path).unwrap();
        writeln!(f, "lines = [\"$cship.session\"]").unwrap();

        let cfg = discover_and_load(None, cship_path.to_str()).unwrap();
        assert_eq!(cfg.lines.as_ref().unwrap()[0], "$cship.session");
    }

    #[test]
    fn test_load_with_source_returns_dedicated_file_variant() {
        // M1: Verify discovery flow returns ConfigSource::DedicatedFile for cship.toml
        let dir = tempfile::tempdir().unwrap();

        let cship_path = dir.path().join("cship.toml");
        let mut f = std::fs::File::create(&cship_path).unwrap();
        writeln!(f, "lines = [\"$cship.cost\"]").unwrap();

        let result = load_with_source(None, dir.path().to_str());
        assert!(
            matches!(result.source, ConfigSource::DedicatedFile(_)),
            "expected DedicatedFile source, got: {}",
            result.source
        );
        assert_eq!(result.config.lines.as_ref().unwrap()[0], "$cship.cost");
    }

    #[test]
    fn test_load_with_source_override_cship_toml_returns_dedicated_file_variant() {
        // Regression: --config override pointing to cship.toml must return DedicatedFile, not Override
        let dir = tempfile::tempdir().unwrap();

        let cship_path = dir.path().join("cship.toml");
        let mut f = std::fs::File::create(&cship_path).unwrap();
        writeln!(f, "lines = [\"$cship.cost\"]").unwrap();

        let result = load_with_source(Some(&cship_path), None);
        assert!(
            matches!(result.source, ConfigSource::DedicatedFile(_)),
            "expected DedicatedFile source for cship.toml override, got: {}",
            result.source
        );
        assert_eq!(result.config.lines.as_ref().unwrap()[0], "$cship.cost");
    }

    #[test]
    fn test_total_duration_alias_deserializes_into_canonical_field() {
        // [cship.cost.total_duration] should populate the same field as
        // [cship.cost.total_duration_ms] (issue #162 alias).
        let toml_alias = r#"
            [cship.cost.total_duration]
            warn_threshold = 30000.0
            warn_style = "yellow"
        "#;
        let toml_canonical = r#"
            [cship.cost.total_duration_ms]
            warn_threshold = 30000.0
            warn_style = "yellow"
        "#;
        let alias_cfg: StarshipToml = toml::from_str(toml_alias).unwrap();
        let canonical_cfg: StarshipToml = toml::from_str(toml_canonical).unwrap();

        let alias_sub = alias_cfg
            .cship
            .as_ref()
            .unwrap()
            .cost
            .as_ref()
            .unwrap()
            .total_duration_ms
            .as_ref()
            .unwrap();
        let canonical_sub = canonical_cfg
            .cship
            .as_ref()
            .unwrap()
            .cost
            .as_ref()
            .unwrap()
            .total_duration_ms
            .as_ref()
            .unwrap();

        assert_eq!(alias_sub.warn_threshold, canonical_sub.warn_threshold);
        assert_eq!(alias_sub.warn_style, canonical_sub.warn_style);
        assert_eq!(alias_sub.warn_threshold, Some(30000.0));
    }

    #[test]
    fn test_total_api_duration_alias_deserializes_into_canonical_field() {
        let toml_alias = r#"
            [cship.cost.total_api_duration]
            warn_threshold = 2000.0
        "#;
        let cfg: StarshipToml = toml::from_str(toml_alias).unwrap();
        let sub = cfg
            .cship
            .as_ref()
            .unwrap()
            .cost
            .as_ref()
            .unwrap()
            .total_api_duration_ms
            .as_ref()
            .unwrap();
        assert_eq!(sub.warn_threshold, Some(2000.0));
    }
}
