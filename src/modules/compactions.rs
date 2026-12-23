//! Compactions module: how many times the current session's context was compacted.
//!
//! Claude Code does not send this number to the statusline, so it is read from the
//! transcript JSONL at `transcript_path`. Every compaction appends a line with
//! `"subtype":"compact_boundary"`, a `uuid`, and `compactMetadata.trigger`
//! (`"auto"` or `"manual"`). Claude Code may copy earlier entries forward, so
//! boundaries are counted by unique `uuid`, not by line.
//!
//! Tokens:
//! - `$cship.compactions`: total, rendered through `format` (`{total}`, `{auto}`, `{manual}`)
//! - `$cship.compactions.auto` / `$cship.compactions.manual`: one count each
//!
//! Under Antigravity CLI the transcript is agy's own JSONL, where each compaction
//! is a step with top-level `"type":"CHECKPOINT"`. It records no trigger, so only
//! the total is known there and the `.auto` / `.manual` tokens render nothing.
//!
//! The transcript is scanned line by line with a substring prefilter, so only lines
//! containing `compact_boundary` (or `CHECKPOINT` under Antigravity) are JSON-parsed.

use std::collections::HashSet;
use std::io::BufRead;

use crate::config::{CompactionsConfig, CshipConfig, SubfieldConfig};
use crate::context::{Context, Host};

const DEFAULT_FORMAT: &str = "{total}";
const DEFAULT_SYMBOL: &str = "↻ ";
const NEEDLE: &str = "compact_boundary";
/// Step type of a compaction in Antigravity CLI's transcript.
const CHECKPOINT: &str = "CHECKPOINT";
const READ_BUF_BYTES: usize = 256 * 1024;

/// Compaction counts for one transcript.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Counts {
    pub total: u64,
    pub auto: u64,
    pub manual: u64,
}

#[derive(serde::Deserialize)]
struct BoundaryLine {
    subtype: Option<String>,
    uuid: Option<String>,
    #[serde(rename = "compactMetadata")]
    compact_metadata: Option<CompactMetadata>,
}

#[derive(serde::Deserialize)]
struct CompactMetadata {
    trigger: Option<String>,
}

#[derive(serde::Deserialize)]
struct StepLine {
    #[serde(rename = "type")]
    kind: Option<String>,
}

/// Count Antigravity CLI compactions: lines whose top-level `type` is
/// `CHECKPOINT`. The steps carry no trigger, so `auto` and `manual` stay 0.
/// Malformed lines and lines that only mention `CHECKPOINT` are ignored.
pub(crate) fn count_checkpoints<R: BufRead>(mut reader: R) -> std::io::Result<Counts> {
    let mut counts = Counts::default();
    let mut line: Vec<u8> = Vec::with_capacity(16 * 1024);
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let Ok(text) = std::str::from_utf8(&line) else {
            continue;
        };
        if !text.contains(CHECKPOINT) {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<StepLine>(text) else {
            continue;
        };
        if entry.kind.as_deref() == Some(CHECKPOINT) {
            counts.total += 1;
        }
    }
    Ok(counts)
}

/// Count unique `compact_boundary` entries in a JSONL stream.
///
/// Lines without the `compact_boundary` substring are skipped without parsing.
/// Malformed lines, lines whose top-level `subtype` is not `compact_boundary`
/// (e.g. a message that merely mentions it), and boundaries without a `uuid`
/// are ignored. A boundary whose trigger is neither `auto` nor `manual` counts
/// toward `total` only.
pub(crate) fn count_compactions<R: BufRead>(mut reader: R) -> std::io::Result<Counts> {
    let mut counts = Counts::default();
    let mut seen: HashSet<String> = HashSet::new();
    let mut line: Vec<u8> = Vec::with_capacity(16 * 1024);
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let Ok(text) = std::str::from_utf8(&line) else {
            continue;
        };
        if !text.contains(NEEDLE) {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<BoundaryLine>(text) else {
            continue;
        };
        if entry.subtype.as_deref() != Some(NEEDLE) {
            continue;
        }
        let Some(uuid) = entry.uuid else {
            tracing::debug!("cship.compactions: compact_boundary without uuid ignored");
            continue;
        };
        if !seen.insert(uuid) {
            continue;
        }
        counts.total += 1;
        match entry
            .compact_metadata
            .as_ref()
            .and_then(|m| m.trigger.as_deref())
        {
            Some("auto") => counts.auto += 1,
            Some("manual") => counts.manual += 1,
            _ => {}
        }
    }
    Ok(counts)
}

/// Resolve the session's compaction counts from `transcript_path`.
///
/// - `transcript_path` absent: `warn!` + `None`.
/// - Transcript file not created yet: `debug!` + zero counts. Claude Code
///   writes the file lazily, so this is the normal state at session start (and
///   under Codex, whose stand-in path is never created).
/// - Any other I/O error: `warn!` + `None`.
fn load_counts(ctx: &Context) -> Option<Counts> {
    let path = match ctx.transcript_path.as_deref() {
        Some(p) => p,
        None => {
            tracing::warn!("cship.compactions: transcript_path absent from context");
            return None;
        }
    };
    // The key includes length and mtime so a transcript that grew between two
    // reads on the same thread (tests, long-lived workers) is scanned again.
    let key = (path.to_string(), ctx.host, file_stamp(path));
    if let Some((cached_key, counts)) = COUNTS_CACHE.with(|c| c.borrow().clone())
        && cached_key == key
    {
        return counts;
    }
    let counts = scan_transcript(path, ctx.host);
    COUNTS_CACHE.with(|c| *c.borrow_mut() = Some((key, counts)));
    counts
}

type Stamp = Option<(u64, Option<std::time::SystemTime>)>;
/// Transcript path, host and stamp, with the counts scanned for them.
type CachedCounts = ((String, Host, Stamp), Option<Counts>);

fn file_stamp(path: &str) -> Stamp {
    std::fs::metadata(path)
        .ok()
        .map(|m| (m.len(), m.modified().ok()))
}

thread_local! {
    /// Per-render memo for `load_counts`, keyed by transcript path, so a line
    /// using `$cship.compactions`, `.auto` and `.manual` scans the transcript once.
    /// Each render runs on a thread of its own (one process per render under
    /// Claude Code, a fresh worker thread per read under `cship codex-mcp`).
    static COUNTS_CACHE: std::cell::RefCell<Option<CachedCounts>> =
        const { std::cell::RefCell::new(None) };
}

fn scan_transcript(path: &str, host: Host) -> Option<Counts> {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            tracing::debug!("cship.compactions: transcript {path} not created yet");
            return Some(Counts::default());
        }
        Err(e) => {
            tracing::warn!("cship.compactions: cannot open transcript {path}: {e}");
            return None;
        }
    };
    let reader = std::io::BufReader::with_capacity(READ_BUF_BYTES, file);
    let counted = if host == Host::Antigravity {
        count_checkpoints(reader)
    } else {
        count_compactions(reader)
    };
    match counted {
        Ok(c) => Some(c),
        Err(e) => {
            tracing::warn!("cship.compactions: cannot read transcript {path}: {e}");
            None
        }
    }
}

fn fill(fmt: &str, c: Counts) -> String {
    fmt.replace("{total}", &c.total.to_string())
        .replace("{auto}", &c.auto.to_string())
        .replace("{manual}", &c.manual.to_string())
}

fn show_zero(cfg: Option<&CompactionsConfig>) -> bool {
    cfg.and_then(|c| c.show_zero).unwrap_or(false)
}

/// Render `$cship.compactions`: total compactions this session.
pub fn render(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    let c_cfg = cfg.compactions.as_ref();
    if c_cfg.and_then(|c| c.disabled) == Some(true) {
        return None;
    }
    let counts = load_counts(ctx)?;
    render_counts(counts, c_cfg)
}

fn render_counts(counts: Counts, c_cfg: Option<&CompactionsConfig>) -> Option<String> {
    if counts.total == 0 && !show_zero(c_cfg) {
        tracing::debug!("cship.compactions: no compactions yet (set show_zero to render 0)");
        return None;
    }
    let fmt = c_cfg
        .and_then(|c| c.format.as_deref())
        .unwrap_or(DEFAULT_FORMAT);
    let symbol = c_cfg
        .and_then(|c| c.symbol.as_deref())
        .unwrap_or(DEFAULT_SYMBOL);
    let style = c_cfg.and_then(|c| c.style.as_deref());
    let warn_threshold = c_cfg.and_then(|c| c.warn_threshold);
    let warn_style = c_cfg.and_then(|c| c.warn_style.as_deref());
    let critical_threshold = c_cfg.and_then(|c| c.critical_threshold);
    let critical_style = c_cfg.and_then(|c| c.critical_style.as_deref());
    let total = counts.total as f64;
    let filled = fill(fmt, counts);

    // Module format (`$value`, `$symbol`, `[...](style)`): `$value` is the total.
    if fmt.contains('$') || fmt.contains('[') {
        let effective_style = crate::ansi::resolve_threshold_style(
            Some(total),
            style,
            warn_threshold,
            warn_style,
            critical_threshold,
            critical_style,
        );
        return crate::format::apply_module_format(
            &filled,
            Some(&counts.total.to_string()),
            Some(symbol),
            effective_style,
        );
    }

    // Plain template: symbol + filled template, styled as a whole.
    Some(crate::ansi::apply_style_with_threshold(
        &format!("{symbol}{filled}"),
        Some(total),
        style,
        warn_threshold,
        warn_style,
        critical_threshold,
        critical_style,
    ))
}

/// Render `$cship.compactions.auto`: automatic compactions this session.
pub fn render_auto(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_sub(ctx, cfg, |c| c.auto.as_ref(), |n| n.auto, "auto")
}

/// Render `$cship.compactions.manual`: `/compact` compactions this session.
pub fn render_manual(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_sub(ctx, cfg, |c| c.manual.as_ref(), |n| n.manual, "manual")
}

fn render_sub(
    ctx: &Context,
    cfg: &CshipConfig,
    sub_of: fn(&CompactionsConfig) -> Option<&SubfieldConfig>,
    count_of: fn(Counts) -> u64,
    name: &str,
) -> Option<String> {
    let c_cfg = cfg.compactions.as_ref();
    let sub_cfg = c_cfg.and_then(sub_of);
    if c_cfg.and_then(|c| c.disabled) == Some(true)
        || sub_cfg.and_then(|c| c.disabled) == Some(true)
    {
        return None;
    }
    if ctx.host == Host::Antigravity {
        tracing::warn!(
            "cship.compactions.{name}: Antigravity CLI does not record whether a compaction was auto or manual"
        );
        return None;
    }
    let counts = load_counts(ctx)?;
    render_sub_count(count_of(counts), name, c_cfg, sub_cfg)
}

fn render_sub_count(
    n: u64,
    name: &str,
    c_cfg: Option<&CompactionsConfig>,
    sub_cfg: Option<&SubfieldConfig>,
) -> Option<String> {
    if n == 0 && !show_zero(c_cfg) {
        tracing::debug!("cship.compactions.{name}: no {name} compactions yet");
        return None;
    }
    let parent = c_cfg.map(|c| c as &dyn crate::config::HasThresholdStyle);
    crate::format::render_styled_value(&n.to_string(), Some(n as f64), sub_cfg, parent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn boundary(uuid: &str, trigger: &str) -> String {
        format!(
            r#"{{"parentUuid":null,"type":"system","subtype":"compact_boundary","content":"Conversation compacted","uuid":"{uuid}","compactMetadata":{{"trigger":"{trigger}","preTokens":123456}}}}"#
        )
    }

    fn count(s: &str) -> Counts {
        count_compactions(Cursor::new(s.as_bytes())).unwrap()
    }

    fn cfg_with(c: CompactionsConfig) -> CshipConfig {
        CshipConfig {
            compactions: Some(c),
            ..Default::default()
        }
    }

    fn ctx_for(path: &std::path::Path) -> Context {
        Context {
            transcript_path: Some(path.to_str().unwrap().to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn test_counts_antigravity_checkpoints() {
        let s = [
            r#"{"step_index":0,"source":"USER","type":"USER_INPUT","status":"DONE","content":"<USER_REQUEST>explain CHECKPOINT steps</USER_REQUEST>"}"#,
            r#"{"step_index":1,"source":"SYSTEM","type":"CHECKPOINT","status":"DONE"}"#,
            r#"{"step_index":2,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE"}"#,
            r#"{"step_index":3,"source":"SYSTEM","type":"CHECKPOINT","status":"DONE"}"#,
            r#"{"type":"CHECKPOINT""#, // truncated line
            r#"{"type":["CHECKPOINT"]}"#, // not a string
            "",
        ]
        .join("\n");
        let counts = count_checkpoints(Cursor::new(s.as_bytes())).unwrap();
        assert_eq!(
            counts,
            Counts {
                total: 2,
                auto: 0,
                manual: 0
            }
        );
        // Claude's counter ignores agy steps, and agy's ignores Claude boundaries.
        assert_eq!(count(&s), Counts::default());
        let claude = boundary("b1", "auto");
        assert_eq!(
            count_checkpoints(Cursor::new(claude.as_bytes())).unwrap(),
            Counts::default()
        );
    }

    #[test]
    fn test_antigravity_render_counts_checkpoints_and_hides_split() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("transcript.jsonl");
        std::fs::write(
            &path,
            format!(
                "{}\n{}\n",
                r#"{"step_index":4,"type":"CHECKPOINT"}"#,
                boundary("b1", "manual")
            ),
        )
        .unwrap();
        let mut ctx = ctx_for(&path);
        ctx.host = Host::Antigravity;
        let cfg = cfg_with(CompactionsConfig {
            show_zero: Some(true),
            ..Default::default()
        });
        assert_eq!(render(&ctx, &cfg).as_deref(), Some("↻ 1"));
        assert_eq!(render_auto(&ctx, &cfg), None);
        assert_eq!(render_manual(&ctx, &cfg), None);
        // Same file under Claude Code: only the compact_boundary counts.
        ctx.host = Host::ClaudeCode;
        assert_eq!(render_manual(&ctx, &cfg).as_deref(), Some("1"));
    }

    #[test]
    fn test_counts_unique_uuids_and_splits_triggers() {
        let s = [
            r#"{"type":"user","message":{"content":"hi"},"uuid":"u1"}"#.to_string(),
            boundary("b1", "auto"),
            boundary("b2", "manual"),
            boundary("b1", "auto"), // copied forward: same uuid
            boundary("b3", "auto"),
            boundary("b2", "manual"),
        ]
        .join("\n");
        assert_eq!(
            count(&s),
            Counts {
                total: 3,
                auto: 2,
                manual: 1
            }
        );
    }

    #[test]
    fn test_malformed_and_unrelated_lines_ignored() {
        let s = [
            "not json at all compact_boundary".to_string(),
            r#"{"subtype":"compact_boundary","uuid":"#.to_string(), // truncated line
            // A message that mentions the subtype in its content is not a boundary.
            r#"{"type":"user","uuid":"m1","message":{"content":"{\"subtype\":\"compact_boundary\"}"}}"#
                .to_string(),
            r#"{"subtype":"compact_boundary","compactMetadata":{"trigger":"auto"}}"#.to_string(), // no uuid
            r#"{"subtype":"compact_boundary","uuid":"x1"}"#.to_string(), // no metadata
            String::new(),
            boundary("b1", "manual"),
        ]
        .join("\n");
        assert_eq!(
            count(&s),
            Counts {
                total: 2,
                auto: 0,
                manual: 1
            }
        );
    }

    #[test]
    fn test_invalid_utf8_line_skipped() {
        let mut bytes = b"\xff\xfecompact_boundary\n".to_vec();
        bytes.extend_from_slice(boundary("b1", "auto").as_bytes());
        let c = count_compactions(Cursor::new(bytes)).unwrap();
        assert_eq!(c.total, 1);
    }

    #[test]
    fn test_empty_input_is_zero() {
        assert_eq!(count(""), Counts::default());
    }

    #[test]
    fn test_empty_file_hidden_by_default_and_zero_with_show_zero() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        std::fs::write(&path, "").unwrap();
        let ctx = ctx_for(&path);
        assert_eq!(render(&ctx, &CshipConfig::default()), None);
        let cfg = cfg_with(CompactionsConfig {
            show_zero: Some(true),
            ..Default::default()
        });
        assert_eq!(render(&ctx, &cfg), Some("↻ 0".to_string()));
    }

    #[test]
    fn test_missing_file_is_zero_not_error() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_for(&dir.path().join("not-yet.jsonl"));
        assert_eq!(load_counts(&ctx), Some(Counts::default()));
        assert_eq!(render(&ctx, &CshipConfig::default()), None);
    }

    #[test]
    fn test_unreadable_path_returns_none() {
        // A directory opens on Unix but fails to read; on Windows it fails to open.
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_for(dir.path());
        assert_eq!(load_counts(&ctx), None);
    }

    #[test]
    fn test_no_transcript_path_returns_none() {
        assert_eq!(render(&Context::default(), &CshipConfig::default()), None);
    }

    #[test]
    fn test_disabled_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        std::fs::write(&path, boundary("b1", "auto")).unwrap();
        let cfg = cfg_with(CompactionsConfig {
            disabled: Some(true),
            ..Default::default()
        });
        assert_eq!(render(&ctx_for(&path), &cfg), None);
        assert_eq!(render_auto(&ctx_for(&path), &cfg), None);
    }

    #[test]
    fn test_render_from_file_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        let body = [boundary("b1", "auto"), boundary("b2", "manual")].join("\n");
        std::fs::write(&path, body).unwrap();
        let ctx = ctx_for(&path);
        let cfg = CshipConfig::default();
        assert_eq!(render(&ctx, &cfg), Some("↻ 2".to_string()));
        assert_eq!(render_auto(&ctx, &cfg), Some("1".to_string()));
        assert_eq!(render_manual(&ctx, &cfg), Some("1".to_string()));
    }

    /// All three tokens share one scan per render; a transcript that grows
    /// afterwards (new length) is scanned again on the same thread.
    #[test]
    fn test_counts_memoised_per_render_and_refreshed_on_growth() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        std::fs::write(&path, boundary("b1", "auto")).unwrap();
        let ctx = ctx_for(&path);
        let cfg = CshipConfig::default();
        assert_eq!(render(&ctx, &cfg), Some("↻ 1".to_string()));
        assert_eq!(
            COUNTS_CACHE.with(|c| c.borrow().as_ref().map(|(_, n)| *n)),
            Some(Some(counts(1, 1, 0)))
        );
        assert_eq!(render_auto(&ctx, &cfg), Some("1".to_string()));

        let body = [boundary("b1", "auto"), boundary("b2", "manual")].join("\n");
        std::fs::write(&path, body).unwrap();
        assert_eq!(render(&ctx, &cfg), Some("↻ 2".to_string()));
        assert_eq!(render_manual(&ctx, &cfg), Some("1".to_string()));
    }

    fn counts(total: u64, auto: u64, manual: u64) -> Counts {
        Counts {
            total,
            auto,
            manual,
        }
    }

    fn threshold_cfg() -> CompactionsConfig {
        CompactionsConfig {
            style: Some("green".into()),
            warn_threshold: Some(2.0),
            warn_style: Some("yellow".into()),
            critical_threshold: Some(4.0),
            critical_style: Some("bold red".into()),
            ..Default::default()
        }
    }

    #[test]
    fn test_threshold_styling() {
        let c = threshold_cfg();
        let green = crate::ansi::apply_style("↻ 1", Some("green"));
        let yellow = crate::ansi::apply_style("↻ 2", Some("yellow"));
        let red = crate::ansi::apply_style("↻ 5", Some("bold red"));
        assert_eq!(render_counts(counts(1, 1, 0), Some(&c)), Some(green));
        assert_eq!(render_counts(counts(2, 1, 1), Some(&c)), Some(yellow));
        assert_eq!(render_counts(counts(5, 3, 2), Some(&c)), Some(red));
    }

    #[test]
    fn test_placeholder_format() {
        let c = CompactionsConfig {
            format: Some("{total} ({auto}a/{manual}m)".into()),
            symbol: Some("C ".into()),
            ..Default::default()
        };
        assert_eq!(
            render_counts(counts(3, 2, 1), Some(&c)),
            Some("C 3 (2a/1m)".to_string())
        );
    }

    #[test]
    fn test_module_format_uses_threshold_style() {
        let c = CompactionsConfig {
            format: Some("[$symbol$value - {auto}a]($style)".into()),
            ..threshold_cfg()
        };
        let expected = crate::ansi::apply_style("↻ 4 - 3a", Some("bold red"));
        assert_eq!(render_counts(counts(4, 3, 1), Some(&c)), Some(expected));
    }

    #[test]
    fn test_sub_count_threshold_against_own_count() {
        let c = threshold_cfg();
        // auto = 2 reaches warn even though it is a sub-count.
        let expected = crate::ansi::apply_style("2", Some("yellow"));
        assert_eq!(render_sub_count(2, "auto", Some(&c), None), Some(expected));
        // manual = 0 hides by default.
        assert_eq!(render_sub_count(0, "manual", Some(&c), None), None);
    }

    #[test]
    fn test_sub_count_own_config_overrides_parent() {
        let c = threshold_cfg();
        let sub = SubfieldConfig {
            style: Some("cyan".into()),
            warn_threshold: Some(10.0),
            format: Some("$value manual".into()),
            ..Default::default()
        };
        let expected = "3 manual".to_string();
        // format path: style resolved from sub (cyan) but not referenced by `$style`.
        assert_eq!(
            render_sub_count(3, "manual", Some(&c), Some(&sub)),
            Some(expected)
        );
    }
}
