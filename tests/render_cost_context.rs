//! End-to-end tests for the cost, context window, context bar and
//! compactions modules.

use predicates::prelude::*;

mod common;
use common::cship;

// ── Story 2.1: Cost module integration tests ──────────────────────────────

#[test]
fn test_cost_renders_dollar_formatted_value() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: cost.total_cost_usd = 0.01234 → "$0.01"
    cship()
        .args(["--config", "tests/fixtures/cost_basic.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("$0.01"));
}

#[test]
fn test_cost_warn_threshold_applies_ansi_style() {
    let json = std::fs::read_to_string("tests/fixtures/cost_warn_value.json").unwrap();
    // cost_warn_value.json: total_cost_usd = 6.0 > warn_threshold 5.0 → ANSI codes
    cship()
        .args(["--config", "tests/fixtures/cost_warn.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("\x1b["));
}

#[test]
fn test_cost_critical_threshold_applies_critical_style() {
    let json = std::fs::read_to_string("tests/fixtures/cost_high.json").unwrap();
    // cost_high.json: total_cost_usd = 12.0 > critical_threshold 10.0 → ANSI codes
    cship()
        .args(["--config", "tests/fixtures/cost_critical.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("\x1b["));
}

#[test]
fn test_cost_disabled_produces_no_output() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    cship()
        .args(["--config", "tests/fixtures/cost_disabled.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

#[test]
fn test_cost_subfields_render_numeric_values() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: total_cost_usd=0.01234, total_duration_ms=45000,
    // total_api_duration_ms=2300, total_lines_added=156, total_lines_removed=23.
    // Duration fields render as human-readable strings (issue #162):
    // 45000ms → "45s"; 2300ms → "2s" (truncated to whole seconds).
    let output = cship()
        .args(["--config", "tests/fixtures/cost_subfields.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("0.0123"),
        "expected '0.0123' in: {stdout:?}"
    );
    assert!(stdout.contains("45s"), "expected '45s' in: {stdout:?}");
    assert!(stdout.contains("2s"), "expected '2s' in: {stdout:?}");
    assert!(stdout.contains("156"), "expected '156' in: {stdout:?}");
    assert!(stdout.contains("23"), "expected '23' in: {stdout:?}");
}

// ── Story 2.2: Context window modules integration tests ───────────────────

#[test]
fn test_context_bar_renders_block_chars_and_percentage() {
    let json = std::fs::read_to_string("tests/fixtures/context_high.json").unwrap();
    // context_high.json: used_percentage = 90.0 → "█████████░90%"
    let output = cship()
        .args(["--config", "tests/fixtures/context_bar_basic.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains('█'),
        "expected filled bar chars: {stdout:?}"
    );
    assert!(stdout.contains("90%"), "expected '90%': {stdout:?}");
}

#[test]
fn test_context_bar_filled_text_reveals_styled_text_from_toml() {
    let json = std::fs::read_to_string("tests/fixtures/context_high.json").unwrap();
    // context_high.json: used_percentage = 90.0; with full_at = 95, 13 of 14 characters show
    let output = cship()
        .args(["--config", "tests/fixtures/context_bar_filled_text.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("\x1b[1mCONTEXT WINDO\x1b[0m"),
        "expected bold revealed text: {stdout:?}"
    );
    assert!(
        stdout.contains("\x1b[2m░\x1b[0m"),
        "expected dimmed track: {stdout:?}"
    );
    assert!(stdout.contains("90%"), "expected '90%': {stdout:?}");
}

/// Renders `$cship.context_bar` from `config` with `context_high.json`
/// (used_percentage = 90.0) on stdin and returns stdout without its trailing newline.
fn render_context_bar_at_90(config: &str) -> String {
    let json = std::fs::read_to_string("tests/fixtures/context_high.json").unwrap();
    let output = cship()
        .args(["--config", config])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end_matches('\n')
        .to_string()
}

#[test]
fn test_context_bar_filled_text_control_chars_are_removed_end_to_end() {
    // filled_text = "\x1b[1mCTX\nWIN": ESC and LF are removed, leaving 9 slots;
    // at 90% 8 show. No escape sequence or line break may reach the status line.
    let stdout = render_context_bar_at_90("tests/fixtures/context_bar_filled_text_control.toml");
    assert_eq!(stdout, "[1mCTXWI░ 90%");
}

#[test]
fn test_context_bar_filled_text_wide_empty_char_keeps_width_end_to_end() {
    // The leading U+0301 is dropped (7 slots); at 90% 6 show, and the 1-column
    // track can't hold a 2-column `⬜`, so it is padded with a space.
    let stdout = render_context_bar_at_90("tests/fixtures/context_bar_filled_text_wide_empty.toml");
    assert_eq!(stdout, "CONTEX  90%");
}

#[test]
fn test_context_bar_full_at_inf_falls_back_to_100_end_to_end() {
    let stdout = render_context_bar_at_90("tests/fixtures/context_bar_full_at_inf.toml");
    assert_eq!(stdout, "█████████░ 90%");
}

#[test]
fn test_context_bar_full_at_above_100_is_kept_end_to_end() {
    // 90 / 150 * 10 = 6 filled slots
    let stdout = render_context_bar_at_90("tests/fixtures/context_bar_full_at_150.toml");
    assert_eq!(stdout, "██████░░░░ 90%");
}

#[test]
fn test_context_bar_blank_part_style_keeps_threshold_style_end_to_end() {
    // A blank filled_style counts as unset, so the text takes the critical style;
    // the italic span written in `format` stops where `$value` starts.
    let stdout = render_context_bar_at_90("tests/fixtures/context_bar_blank_part_style.toml");
    assert!(
        stdout.starts_with("\x1b[3mCTX \x1b[0m\x1b[1;31mCONTEXT WIND\x1b[0m"),
        "expected critical-styled text after the italic prefix: {stdout:?}"
    );
    assert!(
        stdout.contains("\x1b[2m░░\x1b[0m \x1b[1;31m90%\x1b[0m tokens"),
        "expected dimmed track, critical percentage and unstyled suffix: {stdout:?}"
    );
}

#[test]
fn test_context_bar_warn_threshold_applies_ansi_style() {
    let json = std::fs::read_to_string("tests/fixtures/context_warn.json").unwrap();
    // context_warn.json: used_percentage = 75.0 > warn_threshold 70.0 → ANSI codes
    cship()
        .args(["--config", "tests/fixtures/context_bar_warn.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("\x1b["));
}

#[test]
fn test_context_bar_critical_threshold_applies_critical_style() {
    let json = std::fs::read_to_string("tests/fixtures/context_high.json").unwrap();
    // context_high.json: used_percentage = 90.0 > critical_threshold 85.0 → ANSI codes
    cship()
        .args(["--config", "tests/fixtures/context_bar_warn.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("\x1b["));
}

#[test]
fn test_context_bar_disabled_produces_no_output() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    cship()
        .args(["--config", "tests/fixtures/context_bar_disabled.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

#[test]
fn test_context_bar_custom_width_5() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: used_percentage = 8.0; width 5 → 0 filled, 5 empty
    let output = cship()
        .args(["--config", "tests/fixtures/context_bar_width.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let total_bar: usize = stdout.chars().filter(|&c| c == '█' || c == '░').count();
    assert_eq!(total_bar, 5, "expected bar width 5 in: {stdout:?}");
    // sample_input_full.json: used_percentage = 8.0; floor(8% of 5) = 0 filled, 5 empty
    let filled: usize = stdout.chars().filter(|&c| c == '█').count();
    let empty: usize = stdout.chars().filter(|&c| c == '░').count();
    assert_eq!(
        filled, 0,
        "expected 0 filled for 8% with width 5: {stdout:?}"
    );
    assert_eq!(empty, 5, "expected 5 empty for 8% with width 5: {stdout:?}");
}

#[test]
fn test_context_window_subfields_render_correctly() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: used_percentage=8, remaining_percentage=92, context_window_size=200000
    let output = cship()
        .args(["--config", "tests/fixtures/context_window_basic.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    // Output format: "8 92 200000\n" — verify each value appears as a space-delimited token
    let tokens: Vec<&str> = stdout.split_whitespace().collect();
    assert_eq!(
        tokens.len(),
        3,
        "expected 3 space-separated tokens: {stdout:?}"
    );
    assert_eq!(tokens[0], "8", "expected used_pct '8': {stdout:?}");
    assert_eq!(tokens[1], "92", "expected remaining_pct '92': {stdout:?}");
    assert_eq!(
        tokens[2], "200000",
        "expected window size '200000': {stdout:?}"
    );
}

#[test]
fn test_context_window_exceeds_200k_false_produces_no_output() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: exceeds_200k_tokens = false → empty output
    cship()
        .args(["--config", "tests/fixtures/context_window_exceeds.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

#[test]
fn test_context_window_exceeds_200k_true_renders_marker() {
    let json = std::fs::read_to_string("tests/fixtures/context_high.json").unwrap();
    // context_high.json: exceeds_200k_tokens = true → ">200k"
    cship()
        .args(["--config", "tests/fixtures/context_window_exceeds.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains(">200k"));
}

#[test]
fn test_context_window_current_usage_tokens() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: current_usage.input_tokens=8500, output_tokens=1200
    let output = cship()
        .args([
            "--config",
            "tests/fixtures/context_window_current_usage.toml",
        ])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("8500"),
        "expected input_tokens in: {stdout:?}"
    );
    assert!(
        stdout.contains("1200"),
        "expected output_tokens in: {stdout:?}"
    );
}

#[test]
fn test_context_window_total_tokens_render_correctly() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: total_input_tokens=15234, total_output_tokens=4521
    let output = cship()
        .args(["--config", "tests/fixtures/context_window_totals.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let tokens: Vec<&str> = stdout.split_whitespace().collect();
    assert_eq!(tokens.len(), 2, "expected 2 tokens: {stdout:?}");
    assert_eq!(
        tokens[0], "15234",
        "expected total_input_tokens: {stdout:?}"
    );
    assert_eq!(
        tokens[1], "4521",
        "expected total_output_tokens: {stdout:?}"
    );
}

// ── Issue #223: `[cship.context_window.used_tokens]` format placeholders ──

/// context_autocompact.json mirrors Claude Code 2.1.336+ on a 1M model: used_percentage
/// (45) is measured against the auto-compact window, while context_window_size is 1M.
/// used = 1000 + 20000 + 160000 = 181000.
fn render_used_tokens(config: &str, input: &str) -> String {
    let json = std::fs::read_to_string(input).unwrap();
    let output = cship()
        .args(["--config", config])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn test_context_window_used_tokens_default_format_unchanged() {
    assert_eq!(
        render_used_tokens(
            "tests/fixtures/context_window_used_tokens.toml",
            "tests/fixtures/context_autocompact.json"
        ),
        "45%(181k/1000k)\n"
    );
    assert_eq!(
        render_used_tokens(
            "tests/fixtures/context_window_used_tokens.toml",
            "tests/fixtures/sample_input_full.json"
        ),
        "8%(16k/200k)\n"
    );
}

#[test]
fn test_context_window_used_tokens_format_used_with_threshold_style() {
    let config = "tests/fixtures/context_window_used_tokens_used.toml";
    // 45% >= warn_threshold 40 → whole value in warn_style (yellow)
    assert_eq!(
        render_used_tokens(config, "tests/fixtures/context_autocompact.json"),
        "\x1b[33m181k\x1b[0m\n"
    );
    // context_high.json: 90% >= critical_threshold 90 → critical_style (bold red)
    assert_eq!(
        render_used_tokens(config, "tests/fixtures/context_high.json"),
        "\x1b[1;31m85k\x1b[0m\n"
    );
    // 8% is below every threshold → unstyled
    assert_eq!(
        render_used_tokens(config, "tests/fixtures/sample_input_full.json"),
        "16k\n"
    );
}

#[test]
fn test_context_window_used_tokens_format_pct_and_size() {
    assert_eq!(
        render_used_tokens(
            "tests/fixtures/context_window_used_tokens_pct_size.toml",
            "tests/fixtures/context_autocompact.json"
        ),
        "\x1b[32m45% of 1000k\x1b[0m\n"
    );
}

// ── compactions ──────────────────────────────────────────────────────────────

/// A `compact_boundary` transcript line as Claude Code writes it.
fn compact_boundary_line(uuid: &str, trigger: &str) -> String {
    format!(
        r#"{{"parentUuid":null,"isSidechain":false,"type":"system","subtype":"compact_boundary","content":"Conversation compacted","isMeta":false,"uuid":"{uuid}","level":"info","compactMetadata":{{"trigger":"{trigger}","preTokens":180000}}}}"#
    )
}

/// Write `lines` as a transcript in a fresh temp dir and return the stdin JSON
/// pointing at it (the dir guard must outlive the cship run).
fn compactions_session(lines: &[String]) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("session.jsonl");
    let mut body = lines.join("\n");
    body.push('\n');
    std::fs::write(&path, body).unwrap();
    let json = serde_json::json!({
        "session_id": "s",
        "transcript_path": path.to_str().unwrap(),
        "model": {"id": "claude-test", "display_name": "Test"},
    })
    .to_string();
    (dir, json)
}

fn render_compactions(config: &str, lines: &[String]) -> String {
    let (_dir, json) = compactions_session(lines);
    let out = cship()
        .args(["--config", config])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn test_compactions_counts_unique_uuids_with_base_style() {
    let user = r#"{"type":"user","uuid":"u1","message":{"content":"hello"}}"#.to_string();
    let lines = [
        user,
        compact_boundary_line("b1", "auto"),
        compact_boundary_line("b1", "auto"), // copied forward, counted once
        "{malformed compact_boundary".to_string(),
    ];
    assert_eq!(
        render_compactions("tests/fixtures/compactions_thresholds.toml", &lines),
        "\x1b[32mC 1 (1a/0m)\x1b[0m\n"
    );
}

#[test]
fn test_compactions_warn_threshold_style() {
    let lines = [
        compact_boundary_line("b1", "auto"),
        compact_boundary_line("b2", "manual"),
        compact_boundary_line("b2", "manual"),
    ];
    assert_eq!(
        render_compactions("tests/fixtures/compactions_thresholds.toml", &lines),
        "\x1b[33mC 2 (1a/1m)\x1b[0m\n"
    );
}

#[test]
fn test_compactions_critical_threshold_style() {
    let lines = [
        compact_boundary_line("b1", "auto"),
        compact_boundary_line("b2", "auto"),
        compact_boundary_line("b3", "manual"),
        compact_boundary_line("b4", "auto"),
    ];
    assert_eq!(
        render_compactions("tests/fixtures/compactions_thresholds.toml", &lines),
        "\x1b[1;31mC 4 (3a/1m)\x1b[0m\n"
    );
}

#[test]
fn test_compactions_subtokens_default_format() {
    let lines = [
        compact_boundary_line("b1", "auto"),
        compact_boundary_line("b2", "auto"),
        compact_boundary_line("b3", "manual"),
    ];
    assert_eq!(
        render_compactions("tests/fixtures/compactions_subtokens.toml", &lines),
        "\x1b[33m↻ 3\x1b[0m | \x1b[33m2\x1b[0m | 1\n"
    );
}

#[test]
fn test_compactions_zero_renders_nothing() {
    let user = r#"{"type":"user","uuid":"u1","message":{"content":"hello"}}"#.to_string();
    assert_eq!(
        render_compactions("tests/fixtures/compactions_thresholds.toml", &[user]),
        ""
    );
}

#[test]
fn test_compactions_missing_transcript_renders_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let json = serde_json::json!({
        "transcript_path": dir.path().join("not-yet.jsonl").to_str().unwrap(),
    })
    .to_string();
    cship()
        .args(["--config", "tests/fixtures/compactions_thresholds.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}
