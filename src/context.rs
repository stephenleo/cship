use serde::Deserialize;
use serde::de::{DeserializeOwned, Deserializer};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Read;

/// Deserialize an optional field that only another host sends, mapping a value
/// of the wrong type to `None` so one odd field cannot fail the whole payload.
fn lenient<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = Value::deserialize(d)?;
    if value.is_null() {
        return Ok(None);
    }
    match T::deserialize(value) {
        Ok(v) => Ok(Some(v)),
        Err(e) => {
            tracing::warn!("cship: ignoring stdin field with unexpected type: {e}");
            Ok(None)
        }
    }
}

/// Deserialize a map of objects, dropping entries of the wrong shape one by one.
fn lenient_map<'de, D, T>(d: D) -> Result<Option<BTreeMap<String, T>>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let Some(entries) = lenient::<D, BTreeMap<String, Value>>(d)? else {
        return Ok(None);
    };
    Ok(Some(
        entries
            .into_iter()
            .filter_map(|(key, value)| match T::deserialize(value) {
                Ok(v) => Some((key, v)),
                Err(e) => {
                    tracing::warn!("cship: ignoring malformed stdin entry {key:?}: {e}");
                    None
                }
            })
            .collect(),
    ))
}

/// Typed representation of the complete Claude Code session JSON payload.
/// Also built from the Codex statusline snapshot by `crate::codex`, and read
/// from Antigravity CLI's statusLine JSON, which follows the same shape with a
/// few fields of its own (see `host` and [`Context::apply_host_fallbacks`]).
/// All fields are `Option<T>` because Claude Code may omit any field depending on
/// session state, mode flags, and version. `deny_unknown_fields` is intentionally
/// NOT used — future Claude Code versions may add fields.
#[derive(Debug, Deserialize, Default)]
pub struct Context {
    pub cwd: Option<String>,
    pub session_id: Option<String>,
    pub transcript_path: Option<String>,
    pub version: Option<String>,
    /// Top-level boolean (NOT inside context_window).
    pub exceeds_200k_tokens: Option<bool>,
    pub model: Option<Model>,
    pub workspace: Option<Workspace>,
    pub output_style: Option<OutputStyle>,
    pub cost: Option<Cost>,
    /// May be entirely absent in some Claude Code versions (confirmed absent in v2.0.31).
    pub context_window: Option<ContextWindow>,
    /// Absent unless vim mode is enabled.
    pub vim: Option<Vim>,
    /// Absent unless --agent flag or agent settings are active.
    pub agent: Option<Agent>,
    /// Reasoning effort level for the session. Absent when the current model does
    /// not support the effort parameter; reflects mid-session `/effort` changes.
    pub effort: Option<Effort>,
    /// Rate limits sent directly by Claude Code via stdin (Pro/Max subscribers).
    /// When present, the usage_limits module uses this instead of making an OAuth API call.
    pub rate_limits: Option<RateLimits>,
    /// Top-level product name. Antigravity CLI sends `"antigravity"`; Claude
    /// Code omits it.
    #[serde(default, deserialize_with = "lenient")]
    pub product: Option<String>,
    /// Active agent mode. Antigravity CLI sends `accept-edits`, `auto` or
    /// `plan`, and omits the field in its default mode.
    #[serde(default, deserialize_with = "lenient")]
    pub cycle_mode: Option<String>,
    /// Antigravity CLI quota buckets, keyed by bucket id (such as
    /// `gemini-weekly`). Mapped onto `rate_limits` at ingest.
    #[serde(default, deserialize_with = "lenient_map")]
    pub quota: Option<BTreeMap<String, QuotaBucket>>,
    /// Which host CLI produced this context. Not deserialized: set from
    /// `product` at ingest for stdin input, and by the Codex adapter.
    #[serde(skip)]
    pub host: Host,
}

/// The host CLI that cship is rendering for.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    /// Claude Code: session JSON piped on stdin, ANSI written to stdout.
    #[default]
    ClaudeCode,
    /// Codex CLI: snapshot delivered over MCP (`cship codex-mcp`).
    Codex,
    /// Antigravity CLI (`agy`): statusLine JSON piped on stdin with
    /// `"product": "antigravity"`.
    Antigravity,
}

impl Host {
    /// Whether the Claude Code login (keychain / credentials file) belongs to the
    /// account this session runs as. Under Codex and Antigravity it describes a
    /// different account, so modules skip the Anthropic OAuth lookups.
    pub fn has_claude_credentials(self) -> bool {
        self == Host::ClaudeCode
    }

    /// Display name for diagnostics.
    pub fn name(self) -> &'static str {
        match self {
            Host::ClaudeCode => "Claude Code",
            Host::Codex => "Codex",
            Host::Antigravity => "Antigravity CLI",
        }
    }
}

/// One Antigravity CLI quota bucket.
#[derive(Debug, Deserialize, Default)]
pub struct QuotaBucket {
    /// Share of the bucket left, from 0 to 1 (`0.25` means 75% used).
    #[serde(default, deserialize_with = "lenient")]
    pub remaining_fraction: Option<f64>,
    /// Reset instant as an ISO 8601 UTC timestamp.
    #[serde(default, deserialize_with = "lenient")]
    pub reset_time: Option<String>,
    /// Seconds until the reset, relative to when the payload was written.
    #[serde(default, deserialize_with = "lenient")]
    pub reset_in_seconds: Option<f64>,
}

#[derive(Debug, Deserialize, Default)]
pub struct RateLimits {
    pub five_hour: Option<RateLimitPeriod>,
    pub seven_day: Option<RateLimitPeriod>,
}

#[derive(Debug, Deserialize, Default)]
pub struct RateLimitPeriod {
    pub used_percentage: Option<f64>,
    pub resets_at: Option<u64>,
}

#[derive(Debug, Deserialize, Default)]
pub struct Model {
    pub id: Option<String>,
    pub display_name: Option<String>,
    /// Reasoning effort as Antigravity CLI sends it. Claude Code sends the
    /// top-level `effort.level` instead; this fills it when that is absent.
    #[serde(default, deserialize_with = "lenient")]
    pub effort: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct Workspace {
    pub current_dir: Option<String>,
    pub project_dir: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct OutputStyle {
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct Cost {
    pub total_cost_usd: Option<f64>,
    /// Session spend as Antigravity CLI names it. Fills `total_cost_usd` when
    /// that is absent.
    #[serde(default, deserialize_with = "lenient")]
    pub total_usd: Option<f64>,
    pub total_duration_ms: Option<u64>,
    pub total_api_duration_ms: Option<u64>,
    pub total_lines_added: Option<i64>,
    pub total_lines_removed: Option<i64>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ContextWindow {
    pub total_input_tokens: Option<u64>,
    pub total_output_tokens: Option<u64>,
    pub context_window_size: Option<u64>,
    /// May be null early in a session (before first API response).
    pub used_percentage: Option<f64>,
    /// May be null early in a session (before first API response).
    pub remaining_percentage: Option<f64>,
    /// Null before the first API call in a session.
    pub current_usage: Option<CurrentUsage>,
}

#[derive(Debug, Deserialize, Default)]
pub struct CurrentUsage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_creation_input_tokens: Option<u64>,
    pub cache_read_input_tokens: Option<u64>,
}

#[derive(Debug, Deserialize, Default)]
pub struct Vim {
    /// "NORMAL" or "INSERT"
    pub mode: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct Agent {
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct Effort {
    /// "low", "medium", "high", "xhigh", or "max".
    pub level: Option<String>,
}

impl Context {
    /// Strip terminal control characters from every untrusted string field.
    ///
    /// Called once at ingest so all downstream consumers (modules, passthrough,
    /// `explain`, cache) receive terminal-safe values regardless of how they render.
    /// Numeric/boolean fields cannot carry control bytes, so only string fields are
    /// touched. See [`crate::ansi::sanitize_control`] for the threat model.
    pub(crate) fn sanitize(&mut self) {
        fn clean(opt: &mut Option<String>) {
            if let Some(s) = opt {
                *s = crate::ansi::sanitize_control(s);
            }
        }
        clean(&mut self.cwd);
        clean(&mut self.session_id);
        clean(&mut self.transcript_path);
        clean(&mut self.version);
        clean(&mut self.product);
        clean(&mut self.cycle_mode);
        if let Some(m) = &mut self.model {
            clean(&mut m.id);
            clean(&mut m.display_name);
            clean(&mut m.effort);
        }
        if let Some(w) = &mut self.workspace {
            clean(&mut w.current_dir);
            clean(&mut w.project_dir);
        }
        if let Some(o) = &mut self.output_style {
            clean(&mut o.name);
        }
        if let Some(v) = &mut self.vim {
            clean(&mut v.mode);
        }
        if let Some(a) = &mut self.agent {
            clean(&mut a.name);
        }
        if let Some(e) = &mut self.effort {
            clean(&mut e.level);
        }
    }
}

/// Antigravity CLI's `product` value.
const ANTIGRAVITY_PRODUCT: &str = "antigravity";

/// Words in a model name that put it on Antigravity's third-party quota pool
/// (`3p-*` buckets) rather than its Gemini pool (`gemini-*`).
const THIRD_PARTY_MODEL_WORDS: &[&str] = &["claude", "anthropic", "opus", "sonnet", "haiku", "gpt"];

impl Context {
    /// Detect the host from `product` and fill the fields modules read from the
    /// names another host uses. Only fills a field that is absent, so Claude
    /// Code input, which sends none of these names, is unchanged.
    ///
    /// - `product: "antigravity"` sets [`Host::Antigravity`].
    /// - `model.effort` fills `effort.level`.
    /// - `cost.total_usd` fills `cost.total_cost_usd`.
    /// - Under Antigravity, `quota` buckets fill `rate_limits` (see [`map_quota`]).
    pub(crate) fn apply_host_fallbacks(&mut self, now: u64) {
        if self.host == Host::ClaudeCode
            && self
                .product
                .as_deref()
                .is_some_and(|p| p.eq_ignore_ascii_case(ANTIGRAVITY_PRODUCT))
        {
            self.host = Host::Antigravity;
        }

        let has_effort = self.effort.as_ref().is_some_and(|e| e.level.is_some());
        if !has_effort && let Some(level) = self.model.as_ref().and_then(|m| m.effort.clone()) {
            self.effort = Some(Effort { level: Some(level) });
        }

        if let Some(cost) = &mut self.cost
            && cost.total_cost_usd.is_none()
        {
            cost.total_cost_usd = cost.total_usd;
        }

        if self.host == Host::Antigravity
            && self.rate_limits.is_none()
            && let Some(quota) = &self.quota
        {
            self.rate_limits = map_quota(quota, self.model.as_ref(), now);
        }
    }
}

/// Map Antigravity CLI quota buckets onto cship's 5h and 7d windows.
///
/// Antigravity's statusLine docs could not be read when this was written, so the
/// bucket ids come from payloads observed in agy 1.3 to 1.5: `gemini-5h` and
/// `gemini-weekly` for Gemini models, `3p-5h` and `3p-weekly` for third-party
/// models (Claude, GPT) routed through agy. The pool is picked from the model
/// name: one naming a third-party model family uses `3p-*`, any other uses
/// `gemini-*`. Buckets of the other pool, and buckets with other ids, are not
/// shown. A bucket without `remaining_fraction` counts as absent.
fn map_quota(
    quota: &BTreeMap<String, QuotaBucket>,
    model: Option<&Model>,
    now: u64,
) -> Option<RateLimits> {
    let pool = if model.is_some_and(is_third_party_model) {
        "3p"
    } else {
        "gemini"
    };
    let period = |suffix: &str| {
        let bucket = quota.get(&format!("{pool}-{suffix}"))?;
        let remaining = match bucket.remaining_fraction {
            Some(r) if r.is_finite() => r.clamp(0.0, 1.0),
            _ => {
                tracing::debug!("cship: quota bucket {pool}-{suffix} has no remaining_fraction");
                return None;
            }
        };
        let resets_at = bucket
            .reset_time
            .as_deref()
            .and_then(crate::cache::iso8601_to_epoch)
            .or_else(|| match bucket.reset_in_seconds {
                Some(s) if s.is_finite() && s >= 0.0 => Some(now.saturating_add(s as u64)),
                _ => None,
            });
        Some(RateLimitPeriod {
            used_percentage: Some((1.0 - remaining) * 100.0),
            resets_at,
        })
    };
    let five_hour = period("5h");
    let seven_day = period("weekly");
    if five_hour.is_none() && seven_day.is_none() {
        tracing::debug!("cship: no {pool}-5h or {pool}-weekly quota bucket in stdin");
        return None;
    }
    Some(RateLimits {
        five_hour,
        seven_day,
    })
}

/// Whether the model name (id or display name) names a third-party model
/// family, matched by whole word so `Gemini 4 Neon` or `gptx` do not count.
fn is_third_party_model(model: &Model) -> bool {
    [model.id.as_deref(), model.display_name.as_deref()]
        .into_iter()
        .flatten()
        .flat_map(|name| name.split(|c: char| !c.is_ascii_alphanumeric()))
        .any(|word| {
            THIRD_PARTY_MODEL_WORDS
                .iter()
                .any(|w| word.eq_ignore_ascii_case(w))
        })
}

/// Deserialize Claude Code session JSON from any reader.
/// Uses exactly one `serde_json::from_str` call — no per-field parsing.
///
/// Returns an error if input is empty or JSON is malformed.
pub fn from_reader(mut reader: impl Read) -> anyhow::Result<Context> {
    let mut input = String::new();
    reader.read_to_string(&mut input)?;
    if input.trim().is_empty() {
        anyhow::bail!("empty stdin: no Claude Code session JSON received");
    }
    let mut ctx: Context = serde_json::from_str(&input)?;
    ctx.sanitize();
    ctx.apply_host_fallbacks(crate::clock::now_epoch());
    Ok(ctx)
}

/// Read stdin to end, then deserialize as Claude Code session JSON.
/// This is the ONLY place in the entire codebase that reads from stdin.
///
/// Returns an error if stdin is empty or JSON is malformed.
pub fn from_stdin() -> anyhow::Result<Context> {
    from_reader(std::io::stdin())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_JSON: &str = include_str!("../tests/fixtures/sample_input_full.json");
    const MINIMAL_JSON: &str = include_str!("../tests/fixtures/sample_input_minimal.json");

    #[test]
    fn test_deserialize_full_payload() {
        let ctx: Context = serde_json::from_str(FULL_JSON).unwrap();
        // Top-level fields
        assert_eq!(ctx.cwd.as_deref(), Some("/home/user/projects/myapp"));
        assert_eq!(ctx.session_id.as_deref(), Some("test-session-id"));
        assert_eq!(
            ctx.transcript_path.as_deref(),
            Some("/home/user/.claude/projects/myapp/transcript.jsonl")
        );
        assert_eq!(ctx.version.as_deref(), Some("1.0.80"));
        assert_eq!(ctx.exceeds_200k_tokens, Some(false));
        // Model
        let model = ctx.model.as_ref().unwrap();
        assert_eq!(model.id.as_deref(), Some("claude-opus-4-6"));
        assert_eq!(model.display_name.as_deref(), Some("Opus"));
        // Workspace
        let ws = ctx.workspace.as_ref().unwrap();
        assert_eq!(ws.current_dir.as_deref(), Some("/home/user/projects/myapp"));
        assert_eq!(ws.project_dir.as_deref(), Some("/home/user/projects/myapp"));
        // OutputStyle
        assert_eq!(
            ctx.output_style.as_ref().unwrap().name.as_deref(),
            Some("default")
        );
        // Cost — all sub-fields
        let cost = ctx.cost.as_ref().unwrap();
        assert_eq!(cost.total_cost_usd, Some(0.01234));
        assert_eq!(cost.total_duration_ms, Some(45000));
        assert_eq!(cost.total_api_duration_ms, Some(2300));
        assert_eq!(cost.total_lines_added, Some(156));
        assert_eq!(cost.total_lines_removed, Some(23));
        // ContextWindow — all sub-fields
        let cw = ctx.context_window.as_ref().unwrap();
        assert_eq!(cw.total_input_tokens, Some(15234));
        assert_eq!(cw.total_output_tokens, Some(4521));
        assert_eq!(cw.context_window_size, Some(200000));
        assert_eq!(cw.used_percentage, Some(8.0));
        assert_eq!(cw.remaining_percentage, Some(92.0));
        let cu = cw.current_usage.as_ref().unwrap();
        assert_eq!(cu.input_tokens, Some(8500));
        assert_eq!(cu.output_tokens, Some(1200));
        assert_eq!(cu.cache_creation_input_tokens, Some(5000));
        assert_eq!(cu.cache_read_input_tokens, Some(2000));
        // Vim
        assert_eq!(ctx.vim.as_ref().unwrap().mode.as_deref(), Some("NORMAL"));
        // Agent
        assert_eq!(
            ctx.agent.as_ref().unwrap().name.as_deref(),
            Some("security-reviewer")
        );
        // Effort
        assert_eq!(ctx.effort.as_ref().unwrap().level.as_deref(), Some("high"));
        // Rate limits
        let rl = ctx.rate_limits.as_ref().unwrap();
        let five = rl.five_hour.as_ref().unwrap();
        assert_eq!(five.used_percentage, Some(23.5));
        assert_eq!(five.resets_at, Some(9_999_999_999u64));
        let seven = rl.seven_day.as_ref().unwrap();
        assert_eq!(seven.used_percentage, Some(67.8));
        assert_eq!(seven.resets_at, Some(9_999_999_999u64));
    }

    #[test]
    fn test_deserialize_minimal_payload() {
        let ctx: Context = serde_json::from_str(MINIMAL_JSON).unwrap();
        assert!(ctx.vim.is_none());
        assert!(ctx.agent.is_none());
        assert!(ctx.effort.is_none());
        assert!(ctx.context_window.is_none());
        assert_eq!(ctx.cost.as_ref().unwrap().total_cost_usd, Some(0.53));
    }

    #[test]
    fn test_unknown_fields_ignored() {
        let json = r#"{"session_id":"abc","cwd":"/","transcript_path":"/t","version":"99.0","exceeds_200k_tokens":false,"unknown_future_field":true,"nested_unknown":{"key":"value"},"model":{"id":"test","display_name":"Test"},"workspace":{"current_dir":"/","project_dir":"/"},"output_style":{"name":"default"},"cost":{"total_cost_usd":0.0}}"#;
        let ctx: Context = serde_json::from_str(json).unwrap();
        assert_eq!(ctx.session_id.as_deref(), Some("abc"));
    }

    #[test]
    fn test_malformed_json_returns_error() {
        let result: Result<Context, _> = serde_json::from_str("not valid json {{{");
        assert!(result.is_err());
    }

    #[test]
    fn test_empty_reader_returns_error() {
        let result = from_reader("".as_bytes());
        assert!(result.is_err());
    }

    #[test]
    fn test_whitespace_only_reader_returns_error() {
        let result = from_reader("   \n\t  ".as_bytes());
        assert!(result.is_err());
    }

    #[test]
    fn test_ingest_strips_control_chars_from_untrusted_fields() {
        // Inject control bytes via unambiguous Rust escapes (ESC = \u{1b},
        // BEL = \u{7}) into every untrusted field, then run the exact sanitize()
        // pass from_reader() applies at ingest. Payloads mimic an OSC title-set,
        // a CSI cursor-up, and an OSC 52 clipboard write smuggled in by a repo.
        let mut ctx = Context {
            cwd: Some("/repo\u{1b}]0;pwned\u{7}".to_string()),
            workspace: Some(Workspace {
                current_dir: Some("/a\u{1b}[1Ab".to_string()),
                project_dir: Some("/p".to_string()),
            }),
            model: Some(Model {
                id: Some("mX".to_string()),
                display_name: Some("Opus\u{1b}]52;c;evil\u{7}".to_string()),
                ..Default::default()
            }),
            vim: Some(Vim {
                mode: Some("NORM\u{1b}AL".to_string()),
            }),
            agent: Some(Agent {
                name: Some("age\u{7}nt".to_string()),
            }),
            effort: Some(Effort {
                level: Some("high".to_string()),
            }),
            ..Default::default()
        };
        ctx.sanitize();
        // Control bytes are gone; the inert printable remnants remain harmless.
        assert_eq!(ctx.cwd.as_deref(), Some("/repo]0;pwned"));
        let ws = ctx.workspace.unwrap();
        assert_eq!(ws.current_dir.as_deref(), Some("/a[1Ab"));
        assert_eq!(ws.project_dir.as_deref(), Some("/p"));
        let model = ctx.model.unwrap();
        assert_eq!(model.id.as_deref(), Some("mX"));
        assert_eq!(model.display_name.as_deref(), Some("Opus]52;c;evil"));
        assert_eq!(ctx.vim.unwrap().mode.as_deref(), Some("NORMAL"));
        assert_eq!(ctx.agent.unwrap().name.as_deref(), Some("agent"));
        assert_eq!(ctx.effort.unwrap().level.as_deref(), Some("high"));
    }

    #[test]
    fn test_from_reader_decodes_then_strips_json_escaped_control() {
        // End-to-end wiring: a JSON  escape decodes to a raw ESC byte,
        // which from_reader()'s sanitize pass must then strip. The escape text is
        // built with a doubled backslash so the JSON literally contains .
        let json = format!(
            r#"{{"cwd": "/repo{esc}]0;x", "model": {{"display_name": "Opus{esc}"}}}}"#,
            esc = "\\u001b"
        );
        let ctx = from_reader(json.as_bytes()).unwrap();
        assert_eq!(ctx.cwd.as_deref(), Some("/repo]0;x"));
        assert_eq!(ctx.model.unwrap().display_name.as_deref(), Some("Opus"));
    }

    fn ingest(json: &str) -> Context {
        let mut ctx: Context = serde_json::from_str(json).unwrap();
        ctx.sanitize();
        ctx.apply_host_fallbacks(1_000_000);
        ctx
    }

    #[test]
    fn test_claude_code_input_unchanged_by_fallbacks() {
        let ctx = ingest(FULL_JSON);
        assert_eq!(ctx.host, Host::ClaudeCode);
        assert_eq!(ctx.effort.unwrap().level.as_deref(), Some("high"));
        assert_eq!(ctx.cost.unwrap().total_cost_usd, Some(0.01234));
        let rl = ctx.rate_limits.unwrap();
        assert_eq!(rl.five_hour.unwrap().used_percentage, Some(23.5));
    }

    #[test]
    fn test_antigravity_product_sets_host_and_maps_fields() {
        let ctx = ingest(
            r#"{"product":"antigravity",
                "model":{"id":"Gemini 4 Hydrogen (High)","display_name":"Gemini 4 Hydrogen (High)","effort":"high"},
                "cost":{"total_usd":0.4213},
                "quota":{
                  "gemini-5h":{"remaining_fraction":0.25,"reset_time":"1970-01-12T13:46:40.000Z","reset_in_seconds":600},
                  "gemini-weekly":{"remaining_fraction":0.9,"reset_in_seconds":86400},
                  "3p-5h":{"remaining_fraction":0.0},
                  "3p-weekly":{"remaining_fraction":0.5}}}"#,
        );
        assert_eq!(ctx.host, Host::Antigravity);
        assert!(!ctx.host.has_claude_credentials());
        assert_eq!(ctx.effort.unwrap().level.as_deref(), Some("high"));
        assert_eq!(ctx.cost.unwrap().total_cost_usd, Some(0.4213));
        let rl = ctx.rate_limits.unwrap();
        let five = rl.five_hour.unwrap();
        assert_eq!(five.used_percentage, Some(75.0));
        // reset_time wins over reset_in_seconds.
        assert_eq!(five.resets_at, Some(1_000_000));
        let seven = rl.seven_day.unwrap();
        assert!((seven.used_percentage.unwrap() - 10.0).abs() < 1e-9);
        assert_eq!(seven.resets_at, Some(1_000_000 + 86_400));
    }

    #[test]
    fn test_antigravity_cycle_mode_parsed() {
        let ctx = ingest(r#"{"product":"antigravity","cycle_mode":"plan"}"#);
        assert_eq!(ctx.host, Host::Antigravity);
        assert_eq!(ctx.cycle_mode.as_deref(), Some("plan"));
        let ctx = ingest(r#"{"product":"antigravity"}"#);
        assert!(ctx.cycle_mode.is_none());
    }

    #[test]
    fn test_antigravity_third_party_model_uses_3p_buckets() {
        let ctx = ingest(
            r#"{"product":"antigravity","model":{"display_name":"Claude Opus 5.5"},
                "quota":{"gemini-5h":{"remaining_fraction":1.0},"3p-weekly":{"remaining_fraction":0.5}}}"#,
        );
        let rl = ctx.rate_limits.unwrap();
        assert!(
            rl.five_hour.is_none(),
            "Gemini 5h bucket must not apply to Claude"
        );
        assert_eq!(rl.seven_day.unwrap().used_percentage, Some(50.0));
    }

    #[test]
    fn test_antigravity_quota_without_known_buckets_is_absent() {
        let ctx = ingest(
            r#"{"product":"antigravity","quota":{
                "gemini-session":{"remaining_fraction":0.5},
                "gemini-5h":{"reset_in_seconds":10},
                "gemini-weekly":"oops"}}"#,
        );
        assert_eq!(ctx.host, Host::Antigravity);
        assert!(ctx.rate_limits.is_none());
    }

    #[test]
    fn test_quota_ignored_outside_antigravity() {
        let ctx = ingest(r#"{"quota":{"gemini-5h":{"remaining_fraction":0.5}}}"#);
        assert_eq!(ctx.host, Host::ClaudeCode);
        assert!(ctx.rate_limits.is_none());
    }

    #[test]
    fn test_primary_fields_win_over_fallbacks() {
        let ctx = ingest(
            r#"{"product":"antigravity","effort":{"level":"low"},"model":{"effort":"max"},
                "cost":{"total_cost_usd":1.0,"total_usd":2.0},
                "rate_limits":{"seven_day":{"used_percentage":5.0}},
                "quota":{"gemini-weekly":{"remaining_fraction":0.0}}}"#,
        );
        assert_eq!(ctx.effort.unwrap().level.as_deref(), Some("low"));
        assert_eq!(ctx.cost.unwrap().total_cost_usd, Some(1.0));
        assert_eq!(
            ctx.rate_limits.unwrap().seven_day.unwrap().used_percentage,
            Some(5.0)
        );
    }

    #[test]
    fn test_odd_antigravity_field_types_do_not_fail_parse() {
        let ctx = from_reader(
            r#"{"product":42,"model":{"display_name":"G","effort":{"x":1}},
                "cost":{"total_usd":"1.0"},"quota":[1,2]}"#
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(ctx.host, Host::ClaudeCode);
        assert_eq!(ctx.model.unwrap().display_name.as_deref(), Some("G"));
        assert!(ctx.effort.is_none());
        assert!(ctx.rate_limits.is_none());
    }

    #[test]
    fn test_third_party_model_matches_whole_words() {
        let m = |name: &str| Model {
            display_name: Some(name.to_string()),
            ..Default::default()
        };
        assert!(is_third_party_model(&m("Claude Sonnet 5.6")));
        assert!(is_third_party_model(&m("GPT-OSS 120B (Medium)")));
        assert!(!is_third_party_model(&m("Gemini 4 Neon (High)")));
        assert!(!is_third_party_model(&m("gptx")));
    }

    #[test]
    fn test_ingest_preserves_clean_fields() {
        // Sanitization must not alter legitimate values (regression guard).
        let ctx: Context = serde_json::from_str(FULL_JSON).unwrap();
        let mut sanitized = serde_json::from_str::<Context>(FULL_JSON).unwrap();
        sanitized.sanitize();
        assert_eq!(ctx.cwd, sanitized.cwd);
        assert_eq!(
            ctx.workspace.unwrap().current_dir,
            sanitized.workspace.unwrap().current_dir
        );
        assert_eq!(
            ctx.model.unwrap().display_name,
            sanitized.model.unwrap().display_name
        );
    }
}
