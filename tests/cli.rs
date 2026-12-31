use assert_cmd::Command;
use assert_cmd::cargo_bin_cmd;
use predicates::prelude::*;

#[allow(dead_code)]
#[path = "../src/doc_blocks.rs"]
mod doc_blocks;

/// Every `cship` subprocess spawned by this test file gets an isolated
/// `CLAUDE_CONFIG_DIR` (coordinator cache dir) and `CLAUDE_HOME` (credential
/// root), each pointing at a fresh, never-reused path (unique per call via
/// an atomic counter + this test binary's own PID, so parallel test threads
/// never collide). `CLAUDE_HOME` is checked before `HOME`/`USERPROFILE` by
/// `platform::home_dir()`, so `get_oauth_token()`'s
/// `~/.claude/.credentials.json` read resolves to a path that never exists,
/// so the file-based credential lookup fails deterministically. On macOS the
/// credential comes from the Keychain (and on Linux `secret-tool` is a
/// fallback); those lookups are not redirected by these variables, so a
/// developer machine with a real login may still find a token. Without this
/// isolation, both the coordinator's shared state file and the file-based
/// credential would be readable/writable by every test in this file.
fn isolated_config_dir() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("cship-cli-test-{}-{n}", std::process::id()))
}

fn cship() -> Command {
    let mut cmd = cargo_bin_cmd!("cship");
    let isolated = isolated_config_dir();
    cmd.env("CLAUDE_CONFIG_DIR", &isolated);
    cmd.env("CLAUDE_HOME", &isolated);
    cmd
}

#[test]
fn test_valid_full_json_exits_zero_with_no_stdout() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    cship().write_stdin(json).assert().success();
}

#[test]
fn test_valid_minimal_json_exits_zero() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_minimal.json").unwrap();
    cship().write_stdin(json).assert().success();
}

#[test]
fn test_empty_stdin_exits_nonzero_with_no_stdout() {
    cship()
        .write_stdin("")
        .assert()
        .failure()
        .stdout("")
        .stderr(predicate::str::contains(
            "failed to parse Claude Code session JSON",
        ));
}

#[test]
fn test_version_flag_short_prints_version() {
    cship()
        .arg("-v")
        .assert()
        .success()
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn test_version_flag_long_prints_version() {
    cship()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn test_malformed_json_exits_nonzero_with_no_stdout() {
    cship()
        .write_stdin("not valid json{{{")
        .assert()
        .failure()
        .stdout("")
        .stderr(predicate::str::contains(
            "failed to parse Claude Code session JSON",
        ));
}

#[test]
fn test_unknown_fields_silently_ignored() {
    let json = r#"{"session_id":"abc","cwd":"/tmp","transcript_path":"/tmp/t.jsonl","version":"1.0","exceeds_200k_tokens":false,"model":{"id":"claude-test","display_name":"Test"},"workspace":{"current_dir":"/tmp","project_dir":"/tmp"},"output_style":{"name":"default"},"cost":{"total_cost_usd":0.0},"unknown_future_field":true,"nested_unknown":{"key":"value"}}"#;
    cship().write_stdin(json).assert().success();
}

#[test]
fn test_config_flag_with_valid_toml_exits_zero() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    cship()
        .args(["--config", "tests/fixtures/sample_starship.toml"])
        .write_stdin(json)
        .assert()
        .success()
        // sample_starship.toml has lines = ["$cship.model $git_branch", "$cship.cost"]
        // model renders "Opus"; git_branch is passthrough (None); cost renders "$0.01"
        .stdout(predicate::str::contains("Opus"));
}

#[test]
fn test_config_flag_with_nonexistent_file_exits_nonzero() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    cship()
        .args(["--config", "/nonexistent/starship.toml"])
        .write_stdin(json)
        .assert()
        .failure()
        .stdout("")
        .stderr(predicate::str::contains("failed to load config"));
}

#[test]
fn test_config_flag_with_malformed_toml_exits_nonzero() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    cship()
        .args(["--config", "tests/fixtures/malformed.toml"])
        .write_stdin(json)
        .assert()
        .failure()
        .stdout("")
        .stderr(predicate::str::contains("failed to load config"));
}

#[test]
fn test_no_local_config_falls_through_to_global_or_default() {
    // sample_input_minimal.json has workspace.current_dir = "/home/user/projects/myapp"
    // which has no starship.toml above it in the test environment.
    // Depending on the machine, this may exercise:
    //   - Step 3: global fallback (~/.config/starship.toml) if it exists, OR
    //   - Step 4: CshipConfig::default() if no global config exists either.
    // Both paths produce exit 0 — the test validates that the discovery
    // chain completes without error when no local config is found.
    // stdout content varies by machine (depends on global starship.toml).
    let json = std::fs::read_to_string("tests/fixtures/sample_input_minimal.json").unwrap();
    cship().write_stdin(json).assert().success();
}

// ── Story 1.4: Rendering pipeline integration tests ──────────────────────

#[test]
fn test_model_renders_display_name_to_stdout() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // model_only.toml: lines = ["$cship.model"], no style → plain text "Opus"
    cship()
        .args(["--config", "tests/fixtures/model_only.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("Opus"));
}

#[test]
fn test_model_with_symbol_renders_symbol_and_name() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // model_styled.toml: symbol = "★ "
    cship()
        .args(["--config", "tests/fixtures/model_styled.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("★ Opus"));
}

#[test]
fn test_model_with_style_renders_ansi_codes() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // model_styled.toml: style = "bold green" → ANSI escape codes in stdout
    cship()
        .args(["--config", "tests/fixtures/model_styled.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("\x1b["));
}

#[test]
fn test_disabled_model_produces_empty_stdout() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // model_disabled.toml: disabled = true → no output
    cship()
        .args(["--config", "tests/fixtures/model_disabled.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

#[test]
fn test_two_row_layout_produces_newline_separated_output() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // two_rows.toml: lines = ["$cship.model", "$cship.model"]
    let output = cship()
        .args(["--config", "tests/fixtures/two_rows.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    // stdout should contain two lines, each with "Opus"
    let lines: Vec<&str> = stdout.trim_end_matches('\n').split('\n').collect();
    assert_eq!(lines.len(), 2, "expected 2 lines; got: {stdout:?}");
    assert!(lines[0].contains("Opus"), "line 0: {}", lines[0]);
    assert!(lines[1].contains("Opus"), "line 1: {}", lines[1]);
}

#[test]
fn test_passthrough_tokens_skipped_silently() {
    // Use inline JSON with a guaranteed-nonexistent workspace path so that
    // starship subprocess spawn fails silently (no WARN) regardless of whether
    // starship is installed on the test machine.
    let json = r#"{"session_id":"test","cwd":"/tmp","transcript_path":"/tmp/t.jsonl","version":"1.0","exceeds_200k_tokens":false,"model":{"id":"test","display_name":"Test"},"workspace":{"current_dir":"/nonexistent_cship_test_path_12345","project_dir":"/tmp"},"output_style":{"name":"default"},"cost":{"total_cost_usd":0.0}}"#;
    // passthrough_only.toml: lines = ["$git_branch"] → None → empty stdout
    cship()
        .args(["--config", "tests/fixtures/passthrough_only.toml"])
        .env("RUST_LOG", "debug")
        .write_stdin(json)
        .assert()
        .success()
        .stdout("")
        .stderr(predicate::str::contains("error").not())
        .stderr(predicate::str::contains("WARN").not());
}

#[test]
fn test_missing_model_logs_warning_to_stderr() {
    // JSON with no model field — triggers tracing::warn! per AC8
    let json = r#"{"session_id":"test","cwd":"/tmp","transcript_path":"/tmp/t.jsonl","version":"1.0","exceeds_200k_tokens":false,"workspace":{"current_dir":"/tmp"},"output_style":{"name":"default"},"cost":{"total_cost_usd":0.0}}"#;
    cship()
        .args(["--config", "tests/fixtures/model_only.toml"])
        .env("RUST_LOG", "warn")
        .write_stdin(json)
        .assert()
        .success()
        .stdout("")
        .stderr(predicate::str::contains("cship.model"));
}

#[test]
fn test_no_lines_config_produces_empty_stdout() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // empty_cship.toml: [cship] with no lines key → cfg.lines is None → no output
    cship()
        .args(["--config", "tests/fixtures/empty_cship.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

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

// ── Story 2.3: Vim and Agent modules integration tests ────────────────────

#[test]
fn test_vim_renders_mode_string() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: vim.mode = "NORMAL"
    cship()
        .args(["--config", "tests/fixtures/vim_basic.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("NORMAL"));
}

#[test]
fn test_vim_applies_symbol_and_style() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // vim_styled.toml: symbol = "✏ ", style = "bold yellow" → ANSI codes present
    cship()
        .args(["--config", "tests/fixtures/vim_styled.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("\x1b["))
        .stdout(predicate::str::contains("✏ "));
}

#[test]
fn test_vim_disabled_produces_no_output() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    cship()
        .args(["--config", "tests/fixtures/vim_disabled.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

#[test]
fn test_vim_absent_produces_no_output() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_minimal.json").unwrap();
    // sample_input_minimal.json has no vim field → empty render
    cship()
        .args(["--config", "tests/fixtures/vim_basic.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

#[test]
fn test_vim_mode_subfield_renders_identically() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // vim_mode_subfield.toml: lines = ["$cship.vim.mode"] → same as $cship.vim
    cship()
        .args(["--config", "tests/fixtures/vim_mode_subfield.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("NORMAL"));
}

#[test]
fn test_agent_renders_name_string() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: agent.name = "security-reviewer"
    cship()
        .args(["--config", "tests/fixtures/agent_basic.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("security-reviewer"));
}

#[test]
fn test_agent_name_subfield_renders_identically() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // agent_name_subfield.toml: lines = ["$cship.agent.name"] → same as $cship.agent
    cship()
        .args(["--config", "tests/fixtures/agent_name_subfield.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("security-reviewer"));
}

#[test]
fn test_agent_disabled_produces_no_output() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    cship()
        .args(["--config", "tests/fixtures/agent_disabled.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

#[test]
fn test_agent_absent_produces_no_output() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_minimal.json").unwrap();
    // sample_input_minimal.json has no agent field → empty render
    cship()
        .args(["--config", "tests/fixtures/agent_basic.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

// ── Effort module integration tests ──────────────────────────────────────

#[test]
fn test_effort_renders_level_string() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: effort.level = "high"
    cship()
        .args(["--config", "tests/fixtures/effort_basic.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("high"));
}

#[test]
fn test_effort_level_subfield_renders_identically() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // effort_level_subfield.toml: lines = ["$cship.effort.level"] → same as $cship.effort
    cship()
        .args(["--config", "tests/fixtures/effort_level_subfield.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("high"));
}

#[test]
fn test_effort_applies_symbol_and_style() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // effort_styled.toml: symbol = "⚡ ", style = "bold magenta" → ANSI codes present
    cship()
        .args(["--config", "tests/fixtures/effort_styled.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("\x1b["))
        .stdout(predicate::str::contains("⚡ "));
}

#[test]
fn test_effort_per_level_style_applies_to_high() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // effort_per_level.toml: high_style = "bold yellow"; effort.level = "high" → ANSI codes
    cship()
        .args(["--config", "tests/fixtures/effort_per_level.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("high"))
        .stdout(predicate::str::contains("\x1b["));
}

#[test]
fn test_effort_disabled_produces_no_output() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    cship()
        .args(["--config", "tests/fixtures/effort_disabled.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

#[test]
fn test_effort_absent_produces_no_output() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_minimal.json").unwrap();
    // sample_input_minimal.json has no effort field → empty render
    cship()
        .args(["--config", "tests/fixtures/effort_basic.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

// ── Story 2.4: Session identity and workspace modules integration tests ───

#[test]
fn test_session_cwd_renders_path() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: cwd = "/home/user/projects/myapp"
    cship()
        .args(["--config", "tests/fixtures/session_cwd.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("/home/user/projects/myapp"));
}

#[test]
fn test_session_id_renders_string() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: session_id = "test-session-id"
    cship()
        .args(["--config", "tests/fixtures/session_id.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("test-session-id"));
}

#[test]
fn test_session_transcript_path_renders_string() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: transcript_path = "/home/user/.claude/projects/myapp/transcript.jsonl"
    cship()
        .args(["--config", "tests/fixtures/session_transcript_path.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "/home/user/.claude/projects/myapp/transcript.jsonl",
        ));
}

#[test]
fn test_session_version_renders_string() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    cship()
        .args(["--config", "tests/fixtures/session_version.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn test_session_output_style_renders_name() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: output_style.name = "default"
    cship()
        .args(["--config", "tests/fixtures/session_output_style.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("default"));
}

#[test]
fn test_workspace_current_dir_renders_path() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: workspace.current_dir = "/home/user/projects/myapp"
    cship()
        .args(["--config", "tests/fixtures/workspace_current_dir.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("/home/user/projects/myapp"));
}

#[test]
fn test_workspace_project_dir_renders_path() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: workspace.project_dir = "/home/user/projects/myapp"
    cship()
        .args(["--config", "tests/fixtures/workspace_project_dir.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("/home/user/projects/myapp"));
}

#[test]
fn test_workspace_absent_produces_no_output() {
    // Inline JSON without workspace field → empty render (AC13)
    let json = r#"{"session_id":"test","cwd":"/tmp","transcript_path":"/t","version":"1.0","exceeds_200k_tokens":false,"model":{"id":"test","display_name":"Test"},"output_style":{"name":"default"},"cost":{"total_cost_usd":0.0}}"#;
    cship()
        .args(["--config", "tests/fixtures/workspace_current_dir.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

#[test]
fn test_session_cwd_absent_produces_no_output() {
    // Inline JSON without cwd field → empty render
    let json = r#"{"session_id":"test","transcript_path":"/t","version":"1.0","exceeds_200k_tokens":false,"model":{"id":"test","display_name":"Test"},"workspace":{"current_dir":"/tmp","project_dir":"/tmp"},"output_style":{"name":"default"},"cost":{"total_cost_usd":0.0}}"#;
    cship()
        .args(["--config", "tests/fixtures/session_cwd.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout("");
}

// ── Story 3.1: cship explain integration tests ────────────────────────────

#[test]
fn test_explain_with_stdin_json_shows_module_names() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    let output = cship()
        .args(["explain"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("cship.model"),
        "expected 'cship.model' in explain output: {stdout}"
    );
}

#[test]
fn test_explain_with_stdin_json_shows_config_line() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    let output = cship()
        .args(["explain"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("using config:"),
        "expected 'using config:' in explain output: {stdout}"
    );
}

#[test]
fn test_explain_with_config_flag() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    let output = cship()
        .args(["explain", "--config", "tests/fixtures/minimal.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("cship.model"),
        "expected module names in explain output: {stdout}"
    );
}

#[test]
fn test_explain_no_stdin_uses_embedded_fallback() {
    // Invoke without piped stdin — process spawned without write_stdin uses TTY detection
    // which triggers the embedded fallback path in load_context()
    let output = cship().args(["explain"]).output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("cship.model"),
        "expected module names from embedded fallback: {stdout}"
    );
    assert!(
        stdout.contains("using config:"),
        "expected config line from embedded fallback: {stdout}"
    );
    // Verify embedded sample_context.json values are actually rendered (model = "Sonnet")
    assert!(
        stdout.contains("Sonnet"),
        "expected 'Sonnet' from embedded sample context: {stdout}"
    );
}

// ── Story 3.2: per-module error hints integration tests ───────────────────

#[test]
fn test_explain_shows_warning_for_disabled_module() {
    // Pipe a minimal JSON with no model data + use config that disables model
    let json = r#"{"model":null}"#;
    let output = cship()
        .args(["explain", "--config", "tests/fixtures/disabled-model.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains('⚠'),
        "expected '⚠' warning indicator in explain output: {stdout}"
    );
    // AC5: verify disabled-specific hint text appears with the actual section name
    assert!(
        stdout.contains("disabled"),
        "expected 'disabled' in hint section: {stdout}"
    );
    assert!(
        stdout.contains("[cship.model]"),
        "expected specific section '[cship.model]' in remediation hint: {stdout}"
    );
}

// ── Story 4.1: Starship passthrough integration tests ─────────────────────

fn starship_available() -> bool {
    std::process::Command::new("starship")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn test_passthrough_directory_renders_when_starship_installed() {
    if !starship_available() {
        return; // skip silently in environments without starship
    }
    // Use a real workspace.current_dir (/tmp) so starship can spawn correctly (AC2).
    let json = r#"{"session_id":"test","cwd":"/tmp","transcript_path":"/tmp/t.jsonl","version":"1.0","exceeds_200k_tokens":false,"model":{"id":"claude-opus-4-6","display_name":"Opus"},"workspace":{"current_dir":"/tmp","project_dir":"/tmp"},"output_style":{"name":"default"},"cost":{"total_cost_usd":0.0}}"#;
    let output = cship()
        .args(["--config", "tests/fixtures/passthrough_directory.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.trim().is_empty(),
        "expected non-empty output from $directory passthrough: {stdout:?}"
    );
}

#[test]
fn test_native_renders_alongside_passthrough_not_installed() {
    // sample_starship.toml: lines = ["$cship.model $git_branch", "$cship.cost"]
    // Native $cship.model renders "Opus" regardless of whether starship is present.
    // Passthrough $git_branch renders via starship (or None silently). No panic, exit 0.
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    cship()
        .args(["--config", "tests/fixtures/sample_starship.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("Opus"));
}

// ── Story 4.2: Cache and CSHIP_* env var integration tests ────────────────

// Unix-only: faking a `starship` binary requires a +x shell script, which has no
// simple equivalent on Windows (Command::new resolves only .exe, not .cmd/.bat).
#[cfg(unix)]
#[test]
fn test_passthrough_env_vars_injected_via_cship_model() {
    // Create a fake starship script that echoes $CSHIP_MODEL to stdout.
    // Uses .env("PATH", ...) on the cship subprocess rather than mutating
    // the test process's global PATH — safe for parallel test execution.
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let dir = std::env::temp_dir().join("cship_inttest_cship_env");
    fs::create_dir_all(&dir).unwrap();
    let script = dir.join("starship");
    fs::write(&script, "#!/bin/sh\nprintf '%s' \"$CSHIP_MODEL\"\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

    let json = r#"{"session_id":"test","cwd":"/tmp","transcript_path":"/tmp/cship_inttest_tp.jsonl","version":"1.0","exceeds_200k_tokens":false,"model":{"id":"claude-opus-4-6","display_name":"IntTestModel"},"workspace":{"current_dir":"/tmp","project_dir":"/tmp"},"output_style":{"name":"default"},"cost":{"total_cost_usd":0.0}}"#;

    let result = cship()
        .args(["--config", "tests/fixtures/passthrough_only.toml"])
        .env("PATH", dir.to_str().unwrap())
        .write_stdin(json)
        .output()
        .unwrap();

    let _ = fs::remove_dir_all(&dir);
    // Clean up cache file and directory written during this test
    let _ = fs::remove_file("/tmp/cship/cship_inttest_tp-starship-git_branch");
    let _ = fs::remove_dir("/tmp/cship");

    assert!(result.status.success());
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(
        stdout.contains("IntTestModel"),
        "expected CSHIP_MODEL value 'IntTestModel' in passthrough output: {stdout:?}"
    );
}

#[test]
fn test_cache_hit_does_not_spawn_subprocess() {
    // Pre-write a cache file at the expected path, then verify cship returns it
    // without needing starship installed. Uses .env("PATH", ...) on the cship
    // subprocess to block starship lookup — safe for parallel test execution.
    use std::fs;

    // Cache path: {dirname(transcript_path)}/cship/{stem}-starship-{module}
    // transcript_path = "/tmp/cship_cache_inttest.jsonl"
    // → /tmp/cship/cship_cache_inttest-starship-git_branch
    let cache_dir = std::path::Path::new("/tmp/cship");
    fs::create_dir_all(cache_dir).unwrap();
    let cache_file = cache_dir.join("cship_cache_inttest-starship-git_branch");
    fs::write(&cache_file, "cached-branch-value").unwrap();

    let json = r#"{"session_id":"test","cwd":"/tmp","transcript_path":"/tmp/cship_cache_inttest.jsonl","version":"1.0","exceeds_200k_tokens":false,"model":{"id":"claude-opus-4-6","display_name":"Opus"},"workspace":{"current_dir":"/tmp","project_dir":"/tmp"},"output_style":{"name":"default"},"cost":{"total_cost_usd":0.0}}"#;

    let result = cship()
        .args(["--config", "tests/fixtures/passthrough_only.toml"])
        // Block starship subprocess to prove the cached value is used instead
        .env("PATH", "/nonexistent_cship_test_dir_42")
        .write_stdin(json)
        .output()
        .unwrap();

    let _ = fs::remove_file(&cache_file);
    let _ = fs::remove_dir(cache_dir);

    assert!(result.status.success());
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(
        stdout.contains("cached-branch-value"),
        "expected cached value in output (no subprocess needed): {stdout:?}"
    );
}

// ── Oh My Posh prompt passthrough ($omp_prompt) ──────────────────────────

/// Session JSON for `$omp_prompt` tests: `cwd`, `workspace.current_dir` and the
/// transcript (so the passthrough cache) all live in `dir`.
fn omp_session_json(dir: &std::path::Path) -> String {
    let d = dir.to_str().unwrap().replace('\\', "\\\\");
    format!(
        r#"{{"session_id":"omp","cwd":"{d}","transcript_path":"{d}/t.jsonl","version":"1.0","model":{{"id":"claude-opus-4-6","display_name":"Opus"}},"workspace":{{"current_dir":"{d}","project_dir":"{d}"}},"cost":{{"total_cost_usd":0.0}}}}"#
    )
}

/// Writes a fake `oh-my-posh` into `dir/bin` that records its arguments, working
/// directory, `$CSHIP_MODEL`, `$COLUMNS` and `$LINES` into `dir/args.txt`, then runs `body`.
#[cfg(unix)]
fn fake_oh_my_posh(dir: &std::path::Path, body: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = bin.join("oh-my-posh");
    let record = dir.join("args.txt");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\n\
             for a in \"$@\"; do printf 'arg=%s\\n' \"$a\"; done > '{rec}'\n\
             printf 'cwd=%s\\nmodel=%s\\ncolumns=%s\\nlines=%s\\n' \"$(pwd -P)\" \"$CSHIP_MODEL\" \"$COLUMNS\" \"$LINES\" >> '{rec}'\n\
             {body}\n",
            rec = record.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

// Prints a two-line prompt with a console title, `final_space` and the input
// line, the way `oh-my-posh print primary --shell generic` does.
#[cfg(unix)]
const FAKE_OMP_PROMPT: &str = r"printf '\033[34mrepo\033[0m \033[32mmain\033[0m\n\033[35m\342\235\257\033[0m \033]0;generic in repo\007'";

#[cfg(unix)]
#[test]
fn test_omp_prompt_renders_flattened_prompt_and_passes_args() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let theme = root.join("theme.omp.json");
    std::fs::write(&theme, "{}").unwrap();
    let bin = fake_oh_my_posh(&root, FAKE_OMP_PROMPT);
    let config = root.join("cship.toml");
    std::fs::write(
        &config,
        format!(
            "[cship]\nlines = [\"$omp_prompt $cship.model\"]\n\n[cship.omp_prompt]\nconfig = '{}'\n",
            theme.display()
        ),
    )
    .unwrap();

    let output = cship()
        .args(["--config", config.to_str().unwrap()])
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        // Oh My Posh pads right-aligned blocks to $COLUMNS, so cship must not pass it on.
        .env("COLUMNS", "80")
        .env("LINES", "24")
        .write_stdin(omp_session_json(&root))
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "\x1b[34mrepo\x1b[0m \x1b[32mmain\x1b[0m Opus\n",
        "title, input line and trailing space must be stripped"
    );

    let record = std::fs::read_to_string(root.join("args.txt")).unwrap();
    let expected = format!(
        "arg=print\narg=primary\narg=--shell=generic\narg=--pwd={r}\narg=--config={t}\ncwd={r}\nmodel=Opus\ncolumns=\nlines=\n",
        r = root.display(),
        t = theme.display()
    );
    assert_eq!(record, expected);
}

#[cfg(unix)]
#[test]
fn test_omp_prompt_keep_input_line_joins_all_lines() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let bin = fake_oh_my_posh(&root, FAKE_OMP_PROMPT);
    let config = root.join("cship.toml");
    std::fs::write(
        &config,
        "[cship]\nlines = [\"$omp_prompt\"]\n\n[cship.omp_prompt]\nkeep_input_line = true\n",
    )
    .unwrap();

    let output = cship()
        .args(["--config", config.to_str().unwrap()])
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env_remove("POSH_THEME")
        .write_stdin(omp_session_json(&root))
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "\x1b[34mrepo\x1b[0m \x1b[32mmain\x1b[0m \x1b[35m\u{276f}\x1b[0m\n"
    );
    // No `[cship.omp_prompt] config` and no POSH_THEME: no --config is passed.
    let record = std::fs::read_to_string(root.join("args.txt")).unwrap();
    assert!(!record.contains("--config"), "{record}");
}

#[cfg(unix)]
#[test]
fn test_omp_prompt_nonzero_exit_renders_nothing_but_other_modules() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let bin = fake_oh_my_posh(&root, "printf 'partial'; exit 3");
    let config = root.join("cship.toml");
    std::fs::write(
        &config,
        "[cship]\nlines = [\"$omp_prompt\", \"$cship.model\"]\n",
    )
    .unwrap();

    cship()
        .args(["--config", config.to_str().unwrap()])
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env_remove("POSH_THEME")
        .env("RUST_LOG", "warn")
        .write_stdin(omp_session_json(&root))
        .assert()
        .success()
        .stdout("Opus\n")
        .stderr(predicate::str::contains("omp_prompt"));
}

#[cfg(unix)]
#[test]
fn test_omp_prompt_missing_config_file_warns_and_skips_subprocess() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let bin = fake_oh_my_posh(&root, FAKE_OMP_PROMPT);
    let config = root.join("cship.toml");
    std::fs::write(
        &config,
        "[cship]\nlines = [\"$omp_prompt $cship.model\"]\n\n[cship.omp_prompt]\nconfig = '/nonexistent_cship/theme.omp.json'\n",
    )
    .unwrap();

    cship()
        .args(["--config", config.to_str().unwrap()])
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("RUST_LOG", "warn")
        .write_stdin(omp_session_json(&root))
        .assert()
        .success()
        .stdout(" Opus\n")
        .stderr(predicate::str::contains("not found"));
    assert!(!root.join("args.txt").exists(), "oh-my-posh must not run");
}

#[test]
fn test_omp_prompt_missing_binary_renders_nothing_and_keeps_other_modules() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let config = root.join("cship.toml");
    std::fs::write(
        &config,
        "[cship]\nlines = [\"$omp_prompt\", \"$cship.model $omp_prompt$cship.cost\"]\n",
    )
    .unwrap();

    cship()
        .args(["--config", config.to_str().unwrap()])
        .env("PATH", root.join("no-bin"))
        .env_remove("POSH_THEME")
        .env("RUST_LOG", "warn")
        .write_stdin(omp_session_json(&root))
        .assert()
        .success()
        .stdout("Opus $0.00\n")
        .stderr(predicate::str::contains("WARN").not());
}

// ── Story 2.5: Per-module format strings integration tests ────────────────

// AC1 — format style span with context_window.used_percentage
#[test]
fn test_context_window_format_style_span() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: context_window.used_percentage = 8.0
    // context_window_format.toml: format = "[ ctx: $value% ]($style)", style = "bold green"
    cship()
        .args(["--config", "tests/fixtures/context_window_format.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("ctx: 8%"));
}

// AC2 — format with symbol in context_bar
#[test]
fn test_context_bar_format_with_symbol() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // context_bar_format.toml: format = "[$value $symbol]($style)", symbol = "🧠"
    cship()
        .args(["--config", "tests/fixtures/context_bar_format.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("🧠"));
}

// AC3 — conditional group with absent vim field → empty output
#[test]
fn test_vim_format_conditional_absent_produces_no_output() {
    // Inline JSON with no "vim" field
    let json = r#"{"model":{"id":"claude-opus-4-6","display_name":"Opus"}}"#;
    cship()
        .args(["--config", "tests/fixtures/vim_format_conditional.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::is_empty());
}

// AC4 — conditional group with present vim field → renders value without parens
#[test]
fn test_vim_format_conditional_present_renders_value() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // sample_input_full.json: vim.mode = "NORMAL"
    cship()
        .args(["--config", "tests/fixtures/vim_format_conditional.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("NORMAL"));
}

// AC6 — literal text in lines[] preserved alongside module token
#[test]
fn test_literal_text_in_lines_preserved() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // literal_text.toml: lines = ["in: $cship.context_window.total_input_tokens"]
    // sample_input_full.json: total_input_tokens = 15234
    cship()
        .args(["--config", "tests/fixtures/literal_text.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("in: 15234"));
}

// ── Story 2.4: stdin rate_limits CLI integration test ─────────────────────

#[test]
fn test_usage_limits_stdin_renders_without_transcript_path() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_rate_limits.json").unwrap();
    let output = cship()
        .args(["--config", "tests/fixtures/usage_limits_stdin.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("5h:"), "expected 5h prefix: {stdout:?}");
    assert!(stdout.contains("7d:"), "expected 7d prefix: {stdout:?}");
    assert!(
        stdout.contains("42%"),
        "expected five_hour_pct 42%: {stdout:?}"
    );
    assert!(
        stdout.contains("75%"),
        "expected seven_day_pct 75%: {stdout:?}"
    );
}

/// Pins the exact `{bar}` output: 42% and 75% on a 3-slot bar floor to 1 and
/// 2 filled slots, in the composite and in the per-window tokens.
#[test]
fn test_usage_limits_bar_placeholder_exact_output() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_rate_limits.json").unwrap();
    let output = cship()
        .args(["--config", "tests/fixtures/usage_limits_bar.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "5h #-- 42% | 7d ##- 75%\n5h #-- 42% 7d ##- 75%\n"
    );
}

// ── Issue #222: a window absent from stdin rate_limits renders nothing ─────

#[test]
fn test_usage_limits_per_window_tokens_hide_window_absent_from_stdin() {
    // The 5h label is matched as "5h:" because the 7d countdown to a
    // far-future reset (e.g. "94937d15h") can itself contain "5h".
    let json =
        std::fs::read_to_string("tests/fixtures/sample_input_rate_limits_seven_day_only.json")
            .unwrap();
    let output = cship()
        .args([
            "--config",
            "tests/fixtures/usage_limits_session_weekly.toml",
        ])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.contains("5h:"),
        "5h token must be hidden: {stdout:?}"
    );
    assert!(!stdout.contains("0%"), "no placeholder 0%: {stdout:?}");
    assert!(!stdout.contains('?'), "no placeholder reset: {stdout:?}");
    assert!(!stdout.contains('|'), "no stray separator: {stdout:?}");
    assert!(!stdout.contains("  "), "no doubled spaces: {stdout:?}");
    // The single leading space is the literal between the two tokens in
    // `lines`; the hidden 5h token itself contributes nothing.
    assert!(
        stdout.starts_with(" 7d: 13% resets in "),
        "only the 7d token must render: {stdout:?}"
    );
    assert_eq!(stdout.lines().count(), 1, "one line: {stdout:?}");
}

#[test]
fn test_usage_limits_composite_omits_window_absent_from_stdin() {
    // "5h:" rather than "5h": the 7d countdown can contain "5h".
    let json =
        std::fs::read_to_string("tests/fixtures/sample_input_rate_limits_seven_day_only.json")
            .unwrap();
    let output = cship()
        .args([
            "--config",
            "tests/fixtures/usage_limits_composite_stdin_only.toml",
        ])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.contains("5h:"),
        "5h half must be omitted: {stdout:?}"
    );
    assert!(!stdout.contains("0%"), "no placeholder 0%: {stdout:?}");
    assert!(!stdout.contains('?'), "no placeholder reset: {stdout:?}");
    assert!(!stdout.contains('|'), "no stray separator: {stdout:?}");
    assert!(!stdout.contains("  "), "no doubled spaces: {stdout:?}");
    assert!(
        stdout.starts_with("7d: 13% resets in "),
        "only the 7d half must render: {stdout:?}"
    );
    assert_eq!(
        stdout.trim_end(),
        stdout.trim(),
        "no leading space: {stdout:?}"
    );
    assert_eq!(stdout.lines().count(), 1, "one line: {stdout:?}");
}

// ── #199: third-party API provider skips the OAuth usage API ───────────────

const PROVIDER_VARS: [&str; 3] = [
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
];
const OAUTH_SKIP_LOG: &str = "skipping OAuth usage API";

/// Session JSON with a `transcript_path` (so the OAuth path is eligible) and,
/// when `with_rate_limits`, the stdin 5h/7d windows from the fixture.
fn provider_session_json(dir: &std::path::Path, with_rate_limits: bool) -> String {
    let raw = std::fs::read_to_string("tests/fixtures/sample_input_rate_limits.json").unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let obj = v.as_object_mut().unwrap();
    obj.insert(
        "transcript_path".into(),
        dir.join("t.jsonl").to_str().unwrap().into(),
    );
    if !with_rate_limits {
        obj.remove("rate_limits");
    }
    v.to_string()
}

/// Runs cship with every provider var removed, then `vars` set. Setting env on
/// the child process keeps this race-free across parallel tests.
fn run_with_provider_env(vars: &[(&str, &str)], stdin: String) -> (String, String) {
    run_with_provider_env_config("tests/fixtures/usage_limits_provider.toml", vars, stdin)
}

fn run_with_provider_env_config(
    config: &str,
    vars: &[(&str, &str)],
    stdin: String,
) -> (String, String) {
    let mut cmd = cship();
    for var in PROVIDER_VARS {
        cmd.env_remove(var);
    }
    for (k, v) in vars {
        cmd.env(k, v);
    }
    let out = cmd
        .args(["--config", config])
        .env("RUST_LOG", "cship=debug")
        .write_stdin(stdin)
        .output()
        .unwrap();
    assert!(out.status.success());
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn test_usage_limits_provider_session_skips_oauth_and_renders_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    for (var, name) in [
        ("CLAUDE_CODE_USE_BEDROCK", "Amazon Bedrock"),
        ("CLAUDE_CODE_USE_VERTEX", "Google Vertex AI"),
        ("CLAUDE_CODE_USE_FOUNDRY", "Microsoft Foundry"),
    ] {
        let (stdout, stderr) =
            run_with_provider_env(&[(var, "1")], provider_session_json(dir.path(), false));
        // Usage tokens hide entirely: no stray separator after the model.
        assert_eq!(stdout, "Test\n", "{var}: {stdout:?}");
        assert!(
            stderr.contains(&format!("session uses {name}; {OAUTH_SKIP_LOG}")),
            "{var}: {stderr}"
        );
        assert!(
            !stderr.contains("credential retrieval failed"),
            "{var}: credential must not be read: {stderr}"
        );
    }
}

#[test]
fn test_usage_limits_provider_session_keeps_stdin_windows() {
    let dir = tempfile::tempdir().unwrap();
    let (stdout, stderr) = run_with_provider_env(
        &[("CLAUDE_CODE_USE_BEDROCK", "true")],
        provider_session_json(dir.path(), true),
    );
    assert_eq!(stdout, "Test 5h: 42% | 7d: 75%\n");
    assert!(stderr.contains(OAUTH_SKIP_LOG), "{stderr}");
}

#[test]
fn test_usage_limits_without_provider_does_not_skip_oauth() {
    let dir = tempfile::tempdir().unwrap();
    for vars in [
        &[][..],
        &[("CLAUDE_CODE_USE_BEDROCK", "0")][..],
        &[("CLAUDE_CODE_USE_VERTEX", "")][..],
        &[("CLAUDE_CODE_USE_FOUNDRY", "false")][..],
    ] {
        let (_stdout, stderr) =
            run_with_provider_env(vars, provider_session_json(dir.path(), false));
        // Whether the (isolated, absent) credential lookup then fails or a
        // host keychain answers varies by machine; the skip must not happen.
        assert!(!stderr.contains(OAUTH_SKIP_LOG), "{vars:?}: {stderr}");
    }
}

// ── #234: third-party API provider hides the OAuth account ─────────────────

const ACCOUNT_SKIP_LOG: &str = "skipping OAuth account lookup";
const ACCOUNT_CONFIG: &str = "tests/fixtures/account_provider.toml";

#[test]
fn test_account_provider_session_skips_oauth_and_renders_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for (var, name) in [
        ("CLAUDE_CODE_USE_BEDROCK", "Amazon Bedrock"),
        ("CLAUDE_CODE_USE_VERTEX", "Google Vertex AI"),
        ("CLAUDE_CODE_USE_FOUNDRY", "Microsoft Foundry"),
    ] {
        let (stdout, stderr) = run_with_provider_env_config(
            ACCOUNT_CONFIG,
            &[(var, "1")],
            provider_session_json(dir.path(), false),
        );
        assert_eq!(stdout, "Test\n", "{var}: {stdout:?}");
        assert!(
            stderr.contains(&format!("session uses {name}; {ACCOUNT_SKIP_LOG}")),
            "{var}: {stderr}"
        );
        assert!(
            !stderr.contains("credential retrieval failed"),
            "{var}: credential must not be read: {stderr}"
        );
    }
}

#[test]
fn test_account_launcher_env_still_renders_with_provider() {
    let dir = tempfile::tempdir().unwrap();
    let (stdout, stderr) = run_with_provider_env_config(
        ACCOUNT_CONFIG,
        &[
            ("CLAUDE_CODE_USE_BEDROCK", "1"),
            (
                "CSHIP_ACCOUNT",
                r#"{"organization_name":"Launcher Org","account_display_name":"Dev"}"#,
            ),
        ],
        provider_session_json(dir.path(), false),
    );
    assert!(stdout.contains("Launcher Org"), "{stdout:?}");
    assert!(!stderr.contains(ACCOUNT_SKIP_LOG), "{stderr}");
}

#[test]
fn test_account_without_provider_does_not_skip_oauth() {
    let dir = tempfile::tempdir().unwrap();
    for vars in [
        &[][..],
        &[("CLAUDE_CODE_USE_BEDROCK", "0")][..],
        &[("CLAUDE_CODE_USE_VERTEX", "")][..],
        &[("CLAUDE_CODE_USE_FOUNDRY", "false")][..],
    ] {
        // Whether the (isolated, absent) credential lookup then fails or a
        // host keychain answers varies by machine; only the skip is asserted.
        let (_stdout, stderr) = run_with_provider_env_config(
            ACCOUNT_CONFIG,
            vars,
            provider_session_json(dir.path(), false),
        );
        assert!(!stderr.contains(ACCOUNT_SKIP_LOG), "{vars:?}: {stderr}");
    }
}

// ── #235: model-scoped weekly limits (`$cship.usage_limits.fable`) ─────────

/// Seeds the shared usage state file in `config_dir` the way a successful
/// usage API fetch would leave it: opus from `seven_day_opus`, Fable from the
/// `limits` list. No credential exists under the isolated config dir, so the
/// binary shows this recent snapshot without fetching (the unreadable-credential
/// grace path).
fn seed_usage_state_with_fable(config_dir: &std::path::Path) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let cache = config_dir.join("cship").join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let state = serde_json::json!({
        "schema_version": 3,
        "token_fingerprint": null,
        "usage": {
            "five_hour_pct": 10.0,
            "seven_day_pct": 20.0,
            "five_hour_resets_at": "",
            "seven_day_resets_at": "",
            "seven_day_opus_pct": 12.0,
            "model_weekly_limits": {
                "fable": {"pct": 18.4, "resets_at": "2099-12-17T21:59:59.989268+00:00"}
            }
        },
        "next_allowed_at_epoch": now + 3600,
        "rate_limit_until_epoch": 0,
        "consecutive_errors": 0,
        "failed_token_fingerprint": null,
        "usage_fetched_at_epoch": now
    });
    std::fs::write(
        cache.join("usage-limits-state-v3.json"),
        serde_json::to_string(&state).unwrap(),
    )
    .unwrap();
}

/// Renders `config` against a seeded state file; returns (stdout, stderr).
fn render_with_seeded_fable_state(config: &str, extra_env: &[(&str, &str)]) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    seed_usage_state_with_fable(dir.path());
    let mut cmd = cship();
    cmd.env("CLAUDE_CONFIG_DIR", dir.path())
        .env("CLAUDE_HOME", dir.path())
        .env("RUST_LOG", "cship=debug");
    for var in PROVIDER_VARS {
        cmd.env_remove(var);
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let out = cmd
        .args(["--config", config])
        .write_stdin(provider_session_json(dir.path(), false))
        .output()
        .unwrap();
    assert!(out.status.success());
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn test_usage_limits_fable_token_renders_from_usage_state() {
    let (stdout, stderr) =
        render_with_seeded_fable_state("tests/fixtures/usage_limits_fable.toml", &[]);
    // A machine with a credential outside the isolated dir (macOS Keychain,
    // Linux `secret-tool`) treats the seeded snapshot as another token's.
    if !stderr.contains("credential retrieval failed") {
        eprintln!("skipping: a host credential was found outside the isolated dir");
        return;
    }
    println!("rendered: {stdout:?}");
    assert_eq!(stdout, "opus 12% fable 18%\n");
}

#[test]
fn test_usage_limits_fable_token_hidden_when_oauth_path_skipped() {
    // With the OAuth path skipped no API data is used, so both API-only tokens
    // hide; only the literal space between them is left.
    for (config, env) in [
        ("tests/fixtures/usage_limits_fable_stdin_only.toml", &[][..]),
        (
            "tests/fixtures/usage_limits_fable.toml",
            &[("CLAUDE_CODE_USE_BEDROCK", "1")][..],
        ),
    ] {
        let (stdout, stderr) = render_with_seeded_fable_state(config, env);
        assert_eq!(stdout, " \n", "{config} {env:?}: {stdout:?}");
        assert!(
            stderr.contains(OAUTH_SKIP_LOG),
            "{config} {env:?}: {stderr}"
        );
    }
}

// ── Story 7.6: Starship-compatible format field integration tests ──────────

#[test]
fn test_format_field_line_break_produces_two_rows() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    // format_line_break.toml: format = "$cship.model$line_break$cship.model"
    let output = cship()
        .args(["--config", "tests/fixtures/format_line_break.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = stdout.trim_end_matches('\n').split('\n').collect();
    assert_eq!(
        lines.len(),
        2,
        "expected 2 lines from format with $line_break; got: {stdout:?}"
    );
    assert!(lines[0].contains("Opus"), "line 0: {}", lines[0]);
    assert!(lines[1].contains("Opus"), "line 1: {}", lines[1]);
}

// ── $fill layout token integration tests ──────────────────────────────────
// These assert leniently: the exact gap width depends on the detected/fallback
// terminal width, which differs across environments. We only check that the
// fill expands (produces its char between the two sides) or collapses.

#[test]
fn test_fill_expands_between_segments() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_minimal.json").unwrap();
    // fill_basic.toml: lines = ["L $fill R"], [cship.fill] symbol = "-"
    let output = cship()
        .args(["--config", "tests/fixtures/fill_basic.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains('L'), "should keep left side: {stdout:?}");
    assert!(stdout.contains('R'), "should keep right side: {stdout:?}");
    assert!(
        stdout.contains('-'),
        "fill should expand into '-' chars: {stdout:?}"
    );
    assert!(
        stdout.trim_end().len() > 10,
        "filled row should be wide: {stdout:?}"
    );
}

#[test]
fn test_fill_disabled_collapses_to_nothing() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_minimal.json").unwrap();
    // fill_disabled.toml: same line but [cship.fill] disabled = true
    let output = cship()
        .args(["--config", "tests/fixtures/fill_disabled.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(stdout.trim_end_matches('\n'), "L  R");
    assert!(
        !stdout.contains('-'),
        "disabled fill must not render: {stdout:?}"
    );
}

#[test]
fn test_config_schema_prints_valid_json_schema() {
    let output = cargo_bin_cmd!("cship")
        .args(["config-schema"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let schema: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("config-schema output must be valid JSON: {e}\n{stdout}"));
    assert!(
        schema["properties"]["cship"].is_object(),
        "expected top-level cship property in schema: {stdout}"
    );
    assert!(
        schema["$defs"]["ModelConfig"]["properties"]["family_style"].is_object(),
        "expected ModelConfig.family_style in schema $defs: {stdout}"
    );
}

#[test]
fn test_codex_mcp_handshake_and_read_render_ui_tree() {
    let snapshot = std::fs::read_to_string("tests/fixtures/codex_snapshot_full.json").unwrap();
    let snapshot: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
    let read = serde_json::json!({
        "jsonrpc": "2.0", "id": 3, "method": "resources/read",
        "params": {
            "uri": "ui://cship/footer",
            "_meta": {"com.openai/codex-statusline-state": snapshot},
        },
    });
    let input = format!(
        "{}\n{}\n{}\n{}\n",
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        read,
    );

    let output = cship()
        .args(["--config", "tests/fixtures/codex_basic.toml", "codex-mcp"])
        .write_stdin(input)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let replies: Vec<serde_json::Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(replies.len(), 3, "notification must not get a reply");
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "cship");
    assert_eq!(
        replies[1]["result"]["tools"][0]["_meta"]["openai/ui"]["entrypoints"][0]["type"],
        "statusline"
    );

    let tree: serde_json::Value = serde_json::from_str(
        replies[2]["result"]["contents"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(tree["type"], "text", "root is one inline text element");
    assert!(!tree.to_string().contains("\"row\""));
    let model = &tree["children"][0];
    assert_eq!(model["props"]["color"], "green");
    assert!(
        model["children"][0]
            .as_str()
            .unwrap()
            .contains("gpt-5.5-codex")
    );
    let rendered = tree.to_string();
    assert!(!rendered.contains('\u{1b}'), "no ANSI escapes in UI tree");
    // `$fill` renders as one space, followed by the context percentage.
    assert_eq!(
        tree["children"][1], " 25",
        "context percentage rendered after the fill: {rendered}"
    );
}

#[test]
fn test_codex_setup_warns_about_disabled_feature_flag() {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config.toml");
    std::fs::write(&config, "[features]\ntui_extensions_statusline = false\n").unwrap();

    let output = cship()
        .args(["codex-setup", "--codex-home"])
        .arg(home.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("+ mcp_servers.cship"), "{stdout}");
    assert!(stdout.contains("+ tui.status_line_provider"), "{stdout}");
    assert!(
        stdout.contains(
            "! Codex: features.tui_extensions_statusline is set but not true, which turns custom status lines off on every Codex release; set it to true"
        ),
        "{stdout}"
    );
    assert!(!stdout.contains("/experimental"), "{stdout}");
    let written = std::fs::read_to_string(&config).unwrap();
    assert!(
        written.contains("tui_extensions_statusline = false"),
        "the user's value is kept: {written}"
    );
}

// ── cship preset ──────────────────────────────────────────────────────────────

const PRESET_NAMES: [&str; 8] = [
    "default",
    "hero",
    "minimal",
    "git-aware",
    "cost-guardian",
    "material-hex",
    "tokyo-night",
    "nerd-fonts",
];

#[test]
fn test_preset_list_shows_every_preset() {
    let output = cship().args(["preset", "--list"]).output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), PRESET_NAMES.len(), "{stdout}");
    for (line, name) in stdout.lines().zip(PRESET_NAMES) {
        assert!(line.starts_with(name), "expected {name} in {line:?}");
        assert!(
            line[name.len()..].trim().len() > 10,
            "expected a description for {name}: {line:?}"
        );
    }
}

#[test]
fn test_preset_name_prints_toml_that_renders() {
    let dir = tempfile::tempdir().unwrap();
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    for name in PRESET_NAMES {
        let output = cship().args(["preset", name]).output().unwrap();
        assert!(output.status.success(), "preset {name} failed");
        let toml = String::from_utf8(output.stdout).unwrap();
        // A CRLF checkout (Git on Windows) embeds the presets with CRLF.
        assert!(
            toml.replace("\r\n", "\n")
                .starts_with(&format!("# cship preset: {name}\n")),
            "{toml}"
        );
        assert!(toml.contains("[cship]"), "{toml}");

        // The printed config drives a real render.
        let path = dir.path().join(name).join("cship.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &toml).unwrap();
        let rendered = cship()
            .args(["--config", path.to_str().unwrap()])
            .write_stdin(json.clone())
            .output()
            .unwrap();
        assert!(rendered.status.success(), "render with {name} failed");
        let stdout = String::from_utf8(rendered.stdout).unwrap();
        assert!(stdout.contains("Opus"), "preset {name} rendered {stdout:?}");
    }
}

#[test]
fn test_preset_unknown_name_fails_without_stdout() {
    cship()
        .args(["preset", "no-such-preset"])
        .assert()
        .failure()
        .stdout("")
        .stderr(predicate::str::contains("possible values"));
}

#[test]
fn test_preset_output_writes_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/cship.toml");
    cship()
        .args(["preset", "minimal", "-o", path.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("Wrote preset minimal"));
    let printed = cship().args(["preset", "minimal"]).output().unwrap().stdout;
    assert_eq!(std::fs::read(&path).unwrap(), printed);
}

#[test]
fn test_preset_output_refuses_existing_file_without_force() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cship.toml");
    std::fs::write(&path, "# mine\n").unwrap();
    cship()
        .args(["preset", "hero", "-o", path.to_str().unwrap()])
        .assert()
        .failure()
        .stdout(predicate::str::contains("--force"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# mine\n");
    let entries = std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(entries, 1, "no backup or temp file is left behind");
}

#[test]
fn test_preset_output_force_replaces_and_backs_up() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cship.toml");
    std::fs::write(&path, "# mine\n").unwrap();
    cship()
        .args(["preset", "hero", "-o", path.to_str().unwrap(), "--force"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Backup:"));
    let printed = cship().args(["preset", "hero"]).output().unwrap().stdout;
    assert_eq!(std::fs::read(&path).unwrap(), printed);
    let backups: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with("cship.toml.cship-backup-"))
        .collect();
    assert_eq!(backups.len(), 1, "{backups:?}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join(&backups[0])).unwrap(),
        "# mine\n"
    );
}

#[test]
fn test_preset_force_requires_output() {
    cship()
        .args(["preset", "hero", "--force"])
        .assert()
        .failure()
        .stdout("");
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

// ── #242: complete docs examples render end to end ───────────────────────

/// README.md and every docs page: the per-key and per-token checks for all
/// docs blocks live in `src/docs_examples.rs`.
fn docs_pages() -> Vec<std::path::PathBuf> {
    let mut pages = vec![std::path::PathBuf::from("README.md")];
    for entry in std::fs::read_dir("docs").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "md") {
            pages.push(path);
        }
    }
    pages.sort();
    pages
}

/// Runs the binary on every complete docs example (`[cship] lines = ...`)
/// and fails on a token the renderer doesn't know, which renders as nothing
/// with an "unknown native module" warning on stderr.
#[test]
fn test_complete_docs_examples_render_every_token() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("cship.toml");
    let mut rendered = 0;
    for page in docs_pages() {
        let file = page.display().to_string();
        let text = std::fs::read_to_string(&page).unwrap();
        for (i, block) in doc_blocks::toml_blocks_with_info(&text)
            .into_iter()
            .enumerate()
        {
            let mut doc: toml::Value = match toml::from_str(&block.body) {
                Ok(doc) => doc,
                Err(e) => panic!("{file} block {}: not valid TOML: {e}", i + 1),
            };
            let has_lines = doc.get("cship").and_then(|c| c.get("lines")).is_some();
            if !block.is_cship_config() || !has_lines {
                continue;
            }
            // Keep usage_limits on stdin so no example reaches the usage API
            // with a developer's real OAuth token.
            let cship_table = doc["cship"].as_table_mut().unwrap();
            let limits = cship_table
                .entry("usage_limits")
                .or_insert_with(|| toml::Value::Table(Default::default()));
            limits
                .as_table_mut()
                .unwrap()
                .insert("stdin_only".into(), toml::Value::Boolean(true));
            let label = format!("{file} block {} (line {})", i + 1, block.line);
            std::fs::write(&config, toml::to_string(&doc).unwrap()).unwrap();
            let output = cship()
                .env("RUST_LOG", "warn")
                .arg("--config")
                .arg(&config)
                .write_stdin(json.clone())
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{label}: exit {:?}", output.status);
            assert!(!stdout.trim().is_empty(), "{label}: rendered nothing");
            assert!(
                !stderr.contains("unknown native module"),
                "{label}: unknown token: {stderr}"
            );
            rendered += 1;
        }
    }
    assert!(rendered >= 15, "only {rendered} complete examples found");
}

/// `cargo binstall cship` downloads the release asset named by
/// `[package.metadata.binstall]` in `Cargo.toml`. Expand its `pkg-url` for
/// every target the release workflow builds and check it names the asset that
/// workflow uploads (`cship-<target>`, plus `.exe` on Windows) under the `v`
/// tag, so a rename on either side can't silently send binstall to a 404.
#[test]
fn binstall_metadata_matches_release_assets() {
    let manifest: toml::Value =
        toml::from_str(&std::fs::read_to_string("Cargo.toml").unwrap()).unwrap();
    let binstall = manifest["package"]
        .get("metadata")
        .and_then(|m| m.get("binstall"))
        .expect("Cargo.toml has no [package.metadata.binstall]");
    assert_eq!(binstall["pkg-fmt"].as_str(), Some("bin"));
    let pkg_url = binstall["pkg-url"].as_str().unwrap();
    let repo = manifest["package"]["repository"].as_str().unwrap();
    let version = manifest["package"]["version"].as_str().unwrap();

    let workflow = std::fs::read_to_string(".github/workflows/release.yml").unwrap();
    assert!(
        workflow.contains("- 'v*'"),
        "release tags are no longer v<version>"
    );
    assert!(workflow.contains(r#""cship-${{ matrix.target }}${EXT}""#));
    let targets: Vec<&str> = workflow
        .lines()
        .filter_map(|l| l.trim().strip_prefix("- target: "))
        .collect();
    assert!(targets.len() >= 6, "found targets: {targets:?}");

    for target in targets {
        let ext = if target.contains("windows") {
            ".exe"
        } else {
            ""
        };
        let url = pkg_url
            .replace("{ repo }", repo)
            .replace("{ version }", version)
            .replace("{ target }", target)
            .replace("{ binary-ext }", ext);
        assert_eq!(
            url,
            format!("{repo}/releases/download/v{version}/cship-{target}{ext}")
        );
    }
}

/// The playground's shared entry point (`cship::playground::render`, which the
/// wasm build on cship.dev calls) prints what the binary prints for the same
/// config and session JSON. The presets used here have no Starship
/// passthrough, `$fill` or clock-dependent module, so the output is stable.
#[test]
fn test_playground_render_matches_binary() {
    let stdin = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    for preset in ["material-hex", "minimal"] {
        let path = format!("presets/{preset}.toml");
        let toml = std::fs::read_to_string(&path).unwrap();
        let isolated = isolated_config_dir();
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_cship"))
            .args(["--config", &path])
            .env("CLAUDE_CONFIG_DIR", &isolated)
            .env("CLAUDE_HOME", &isolated)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                child.stdin.take().unwrap().write_all(stdin.as_bytes())?;
                child.wait_with_output()
            })
            .unwrap();
        assert!(output.status.success(), "{preset}: cship exited non-zero");
        let printed = String::from_utf8(output.stdout).unwrap();

        let rendered = cship::playground::render(&stdin, &toml, None).unwrap();
        assert!(!rendered.is_empty(), "{preset}: empty render");
        assert_eq!(rendered + "\n", printed, "{preset}");
    }
}

// ── #260: Antigravity CLI (`agy`) statusLine input ─────────────────────────

const AGY_INPUT: &str = "tests/fixtures/antigravity_input.json";
const AGY_CONFIG: &str = "tests/fixtures/antigravity_basic.toml";

/// Renders `config` against `stdin` with a seeded usage state in the isolated
/// config dir, so any read of Claude's usage data would show up in the output
/// as 5h 10% / 7d 20%. Returns (stdout, stderr).
fn render_agy(config: &str, stdin: &str) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    seed_usage_state_with_fable(dir.path());
    let mut cmd = cship();
    cmd.env("CLAUDE_CONFIG_DIR", dir.path())
        .env("CLAUDE_HOME", dir.path())
        .env("RUST_LOG", "cship=debug");
    for var in PROVIDER_VARS {
        cmd.env_remove(var);
    }
    let out = cmd
        .args(["--config", config])
        .write_stdin(stdin.to_string())
        .output()
        .unwrap();
    assert!(out.status.success());
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn test_antigravity_renders_from_agy_fields() {
    let stdin = std::fs::read_to_string(AGY_INPUT).unwrap();
    let (stdout, stderr) = render_agy(AGY_CONFIG, &stdin);
    // model.effort → effort, cost.total_usd → cost, gemini-5h / gemini-weekly
    // remaining_fraction 0.25 / 0.6 → 75% / 40% used, two CHECKPOINT steps →
    // ↻ 2. `.manual` renders nothing: agy records no trigger.
    assert_eq!(
        stdout,
        "Gemini 4 Hydrogen (High) | high | $0.42 | 5h: 75% | 7d: 40% | ↻ 2\n"
    );
    assert!(
        stderr.contains("Antigravity CLI host; skipping OAuth usage API"),
        "{stderr}"
    );
    assert!(
        !stderr.contains("credential retrieval failed"),
        "credential must not be read under Antigravity: {stderr}"
    );
}

#[test]
fn test_antigravity_claude_model_uses_third_party_quota() {
    let raw = std::fs::read_to_string(AGY_INPUT).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    v["model"] = serde_json::json!({
        "id": "Claude Opus 5.5",
        "display_name": "Claude Opus 5.5",
        "effort": "max"
    });
    let (stdout, _) = render_agy(AGY_CONFIG, &v.to_string());
    // 3p-5h remaining 1 → 0%, 3p-weekly remaining 0.1 → 90%.
    assert_eq!(
        stdout,
        "Claude Opus 5.5 | max | $0.42 | 5h: 0% | 7d: 90% | ↻ 2\n"
    );
}

#[test]
fn test_antigravity_without_quota_hides_usage_limits() {
    let raw = std::fs::read_to_string(AGY_INPUT).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    v.as_object_mut().unwrap().remove("quota");
    let (stdout, stderr) = render_agy(AGY_CONFIG, &v.to_string());
    // No Claude data fills the gap: the segment renders nothing.
    assert_eq!(stdout, "Gemini 4 Hydrogen (High) | high | $0.42 |  | ↻ 2\n");
    assert!(!stderr.contains("credential retrieval failed"), "{stderr}");
}

#[test]
fn test_antigravity_seeded_state_would_show_under_claude_code() {
    // Control for the tests above: without `product`, the same seeded usage
    // state renders, so a leak into Antigravity would be visible there.
    let raw = std::fs::read_to_string(AGY_INPUT).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    v.as_object_mut().unwrap().remove("product");
    let (stdout, stderr) = render_agy(AGY_CONFIG, &v.to_string());
    // A machine with a credential outside the isolated dir (macOS Keychain,
    // Linux `secret-tool`) treats the seeded snapshot as another token's.
    if !stderr.contains("credential retrieval failed") {
        return;
    }
    assert!(stdout.contains("5h: 10% | 7d: 20%"), "{stdout:?}");
}

#[test]
fn test_antigravity_skips_oauth_account_lookup() {
    let stdin = std::fs::read_to_string(AGY_INPUT).unwrap();
    let (stdout, stderr) = render_agy(ACCOUNT_CONFIG, &stdin);
    assert_eq!(stdout, "Gemini 4 Hydrogen (High)\n");
    assert!(
        stderr.contains("OAuth lookup skipped under Antigravity CLI"),
        "{stderr}"
    );
    assert!(!stderr.contains("credential retrieval failed"), "{stderr}");
}

const AGY_CYCLE_MODE_CONFIG: &str = "tests/fixtures/antigravity_cycle_mode.toml";

#[test]
fn test_antigravity_cycle_mode_plan_renders_styled() {
    let raw = std::fs::read_to_string(AGY_INPUT).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    v["cycle_mode"] = serde_json::json!("plan");
    let (stdout, _) = render_agy(AGY_CYCLE_MODE_CONFIG, &v.to_string());
    // plan gets its built-in "bold cyan" style.
    assert_eq!(stdout, "Gemini 4 Hydrogen (High) | \x1b[1;36mplan\x1b[0m\n");
}

#[test]
fn test_antigravity_cycle_mode_absent_renders_nothing() {
    let stdin = std::fs::read_to_string(AGY_INPUT).unwrap();
    let (stdout, stderr) = render_agy(AGY_CYCLE_MODE_CONFIG, &stdin);
    assert_eq!(stdout, "Gemini 4 Hydrogen (High) | \n");
    assert!(
        stderr.contains("cship.cycle_mode: cycle_mode absent"),
        "{stderr}"
    );
    assert!(
        !stderr.contains("WARN"),
        "default mode must not warn: {stderr}"
    );
}

#[test]
fn test_antigravity_explain_sample_file_applies_host_fallbacks() {
    // With no piped stdin, explain reads ~/.config/cship/sample-context.json. That path
    // must detect the host and apply agy's field fallbacks like piped stdin does.
    let home = isolated_config_dir();
    let sample_dir = home.join(".config").join("cship");
    std::fs::create_dir_all(&sample_dir).unwrap();
    std::fs::copy(AGY_INPUT, sample_dir.join("sample-context.json")).unwrap();
    let out = cship()
        .args(["--config", AGY_CONFIG, "explain"])
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("CLAUDE_CONFIG_DIR", &home)
        .env("CLAUDE_HOME", &home)
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("$0.42"),
        "agy cost.total_usd fallback missing: {stdout}"
    );
    assert!(
        stdout.contains("under Antigravity CLI only the host's own limits are shown"),
        "{stdout}"
    );
}

#[test]
fn test_antigravity_explain_names_host_instead_of_probing_credentials() {
    let stdin = std::fs::read_to_string(AGY_INPUT).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&stdin).unwrap();
    v.as_object_mut().unwrap().remove("quota");
    let isolated = isolated_config_dir();
    let out = cship()
        .args(["--config", AGY_CONFIG, "explain"])
        .env("CLAUDE_CONFIG_DIR", &isolated)
        .env("CLAUDE_HOME", &isolated)
        .write_stdin(v.to_string())
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("under Antigravity CLI only the host's own limits are shown"),
        "{stdout}"
    );
    assert!(
        !stdout.contains("no Claude Code credential found"),
        "{stdout}"
    );
}

/// `cship uninstall` against a temp home that holds all three agent configs.
/// Every variable that locates a home dir or an install dir points into the
/// temp dir, so the test never reads or changes the real home and never
/// removes a real binary: `CLAUDE_HOME` (checked first by `home_dir()`),
/// `HOME`, `USERPROFILE`, `CODEX_HOME`, and `LOCALAPPDATA` (the Windows
/// installer's binary dir).
#[test]
fn test_uninstall_cleans_all_agent_configs() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let write = |rel: &str, text: &str| {
        let path = home.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    };
    let bin_name = if cfg!(windows) { "cship.exe" } else { "cship" };
    let fake_bin = write(&format!(".local/bin/{bin_name}"), "fake binary");
    let claude = write(
        ".claude/settings.json",
        r#"{"model":"opus","statusLine":{"type":"command","command":"cship"}}"#,
    );
    let agy_original =
        r#"{"statusLine":{"type":"command","command":"starship statusline"},"ui":{}}"#;
    let agy = write(".gemini/antigravity-cli/settings.json", agy_original);
    let codex_home = home.join("codex-home");
    let codex_original = "\
# my codex config
model = \"gpt-5.5\"

[features]
tui_extensions_statusline = true

[tui]
animations = false # keep me
status_line_provider = { server = \"cship\", tool = \"statusline\" }

[mcp_servers.cship]
command = \"cship\"
args = [\"codex-mcp\"]
";
    let codex = write("codex-home/config.toml", codex_original);
    let cache = home.join(".claude/projects/abc123/cship");
    std::fs::create_dir_all(&cache).unwrap();

    let out = cship()
        .arg("uninstall")
        .env("CLAUDE_HOME", home)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CODEX_HOME", &codex_home)
        .env("LOCALAPPDATA", home.join("localappdata"))
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let stdout = String::from_utf8(out).unwrap();

    assert!(!fake_bin.exists(), "binary in the temp home removed");
    assert!(!cache.exists(), "cache dir removed");

    let claude_after: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&claude).unwrap()).unwrap();
    assert_eq!(claude_after, serde_json::json!({"model": "opus"}));

    assert_eq!(
        std::fs::read_to_string(&agy).unwrap(),
        agy_original,
        "a statusLine that is not cship is kept"
    );
    assert!(stdout.contains("Kept \"statusLine\""), "{stdout}");

    assert_eq!(
        std::fs::read_to_string(&codex).unwrap(),
        "\
# my codex config
model = \"gpt-5.5\"

[features]
tui_extensions_statusline = true

[tui]
animations = false # keep me
"
    );
    let backups: Vec<_> = std::fs::read_dir(&codex_home)
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("config.toml.cship-backup-")
        })
        .collect();
    assert_eq!(backups.len(), 1, "one backup written");
    assert_eq!(
        std::fs::read_to_string(backups[0].path()).unwrap(),
        codex_original
    );
    assert!(
        stdout.contains("Removed mcp_servers.cship and tui.status_line_provider"),
        "{stdout}"
    );
}

/// Run `cship uninstall` with every home and install location in `home`, and
/// `CLAUDE_CONFIG_DIR` set to `config_dir`. Returns stdout.
fn run_uninstall(home: &std::path::Path, config_dir: &std::path::Path) -> String {
    run_uninstall_in(home, config_dir, home)
}

/// [`run_uninstall`] from the working directory `cwd`, so a relative
/// `config_dir` resolves against it.
fn run_uninstall_in(
    home: &std::path::Path,
    config_dir: &std::path::Path,
    cwd: &std::path::Path,
) -> String {
    let out = cship()
        .arg("uninstall")
        .current_dir(cwd)
        .env("CLAUDE_CONFIG_DIR", config_dir)
        .env("CLAUDE_HOME", home)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CODEX_HOME", home.join("codex-home"))
        .env("LOCALAPPDATA", home.join("localappdata"))
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

const CSHIP_SETTINGS: &str =
    r#"{"model":"opus","statusLine":{"type":"command","command":"cship"}}"#;

fn read_json(path: &std::path::Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn test_uninstall_cleans_settings_in_claude_config_dir_and_default_dir() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    for config_dir in [".claude", "alt-claude"] {
        write_in(home, &format!("{config_dir}/settings.json"), CSHIP_SETTINGS);
    }
    write_in(home, "alt-claude/projects/abc/cship/x", "");

    let stdout = run_uninstall(home, &home.join("alt-claude"));

    for config_dir in [".claude", "alt-claude"] {
        assert_eq!(
            read_json(&home.join(config_dir).join("settings.json")),
            serde_json::json!({"model": "opus"}),
            "{stdout}"
        );
    }
    // Only the settings are cleaned there, not `projects`.
    assert!(home.join("alt-claude/projects/abc/cship/x").exists());
}

#[test]
fn test_uninstall_keeps_one_claude_settings_file_and_cleans_the_other() {
    let foreign = r#"{"statusLine":{"type":"command","command":"starship statusline"}}"#;
    for original in ["not valid json {{{", foreign] {
        for (kept, cleaned) in [(".claude", "alt-claude"), ("alt-claude", ".claude")] {
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path();
            write_in(home, &format!("{kept}/settings.json"), original);
            write_in(home, &format!("{cleaned}/settings.json"), CSHIP_SETTINGS);

            let stdout = run_uninstall(home, &home.join("alt-claude"));

            assert_eq!(
                std::fs::read_to_string(home.join(kept).join("settings.json")).unwrap(),
                original
            );
            assert_eq!(
                read_json(&home.join(cleaned).join("settings.json")),
                serde_json::json!({"model": "opus"}),
                "{stdout}"
            );
        }
    }
}

#[test]
fn test_uninstall_reports_claude_config_dir_once_when_it_is_the_default() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_in(home, ".claude/settings.json", CSHIP_SETTINGS);

    let stdout = run_uninstall(home, &home.join(".claude"));

    assert_eq!(
        read_json(&home.join(".claude/settings.json")),
        serde_json::json!({"model": "opus"})
    );
    let settings = home.join(".claude").join("settings.json");
    assert_eq!(
        stdout.matches(&settings.display().to_string()).count(),
        2, // the file and its backup
        "{stdout}"
    );
}

/// `~/.claude/settings.json` was cleaned, and only once: a second pass over
/// the same file would report that `statusLine` is not found.
fn assert_cleaned_once(home: &std::path::Path, stdout: &str) {
    assert_eq!(
        read_json(&home.join(".claude/settings.json")),
        serde_json::json!({"model": "opus"}),
        "{stdout}"
    );
    assert!(!stdout.contains("not found in"), "{stdout}");
    assert_eq!(
        stdout.matches("Removed \"statusLine\"").count(),
        1,
        "{stdout}"
    );
}

#[test]
fn test_uninstall_cleans_once_when_claude_config_dir_is_relative() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_in(home, ".claude/settings.json", CSHIP_SETTINGS);

    let stdout = run_uninstall_in(home, std::path::Path::new(".claude"), home);

    assert_cleaned_once(home, &stdout);
}

#[cfg(unix)]
#[test]
fn test_uninstall_cleans_once_when_claude_config_dir_links_to_default() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_in(home, ".claude/settings.json", CSHIP_SETTINGS);
    std::os::unix::fs::symlink(home.join(".claude"), home.join("claude-link")).unwrap();

    let stdout = run_uninstall(home, &home.join("claude-link"));

    assert_cleaned_once(home, &stdout);
}

// ── #268: `cship doctor` ───────────────────────────────────────────────────

/// A temp home for `cship doctor`, with a valid `~/.config/cship.toml`.
fn doctor_home() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write_in(
        dir.path(),
        ".config/cship.toml",
        "[cship]\nlines = [\"$cship.model\"]\n",
    );
    std::fs::create_dir_all(dir.path().join("empty-bin")).unwrap();
    dir
}

fn write_in(home: &std::path::Path, rel: &str, text: &str) {
    let path = home.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Claude Code settings whose `statusLine` runs `command`.
fn claude_status_line(home: &std::path::Path, command: &str) {
    let settings = serde_json::json!({
        "statusLine": {"type": "command", "command": command}
    });
    write_in(home, ".claude/settings.json", &settings.to_string());
}

/// The cship binary under test, quoted as a shell command line.
fn this_cship_command() -> String {
    format!("\"{}\"", env!("CARGO_BIN_EXE_cship"))
}

/// Every file under `dir`, with its contents, to show doctor changed nothing.
fn snapshot(dir: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(snapshot(&path));
        } else {
            out.push((path.clone(), std::fs::read(&path).unwrap()));
        }
    }
    out.sort();
    out
}

/// Run `cship doctor` with every home and install location in `home`, from
/// `home` as the current directory, and `PATH` set to an empty directory so a
/// bare `cship` never resolves to a real install. Returns stdout and the exit
/// code.
fn run_doctor(home: &std::path::Path) -> (String, i32) {
    run_doctor_with(home, None)
}

/// The managed settings file doctor reads in tests, in place of the machine's
/// real one. Absent unless a test writes it.
fn managed_settings(home: &std::path::Path) -> std::path::PathBuf {
    home.join("managed").join("managed-settings.json")
}

/// [`run_doctor`] with `CLAUDE_CONFIG_DIR` set to `config_dir`, or removed.
fn run_doctor_with(home: &std::path::Path, config_dir: Option<&std::path::Path>) -> (String, i32) {
    run_doctor_from(home, home, config_dir)
}

/// [`run_doctor_with`] started from `cwd` instead of `home`.
fn run_doctor_from(
    home: &std::path::Path,
    cwd: &std::path::Path,
    config_dir: Option<&std::path::Path>,
) -> (String, i32) {
    let mut cmd = cship();
    match config_dir {
        Some(dir) => cmd.env("CLAUDE_CONFIG_DIR", dir),
        None => cmd.env_remove("CLAUDE_CONFIG_DIR"),
    };
    let out = cmd
        .arg("doctor")
        .current_dir(cwd)
        .env("CLAUDE_HOME", home)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CODEX_HOME", home.join("codex-home"))
        .env("PATH", home.join("empty-bin"))
        .env("CSHIP_MANAGED_SETTINGS", managed_settings(home))
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        out.status.code().unwrap(),
    )
}

#[test]
fn test_doctor_claude_code_wired_to_this_binary_passes() {
    let home = doctor_home();
    claude_status_line(home.path(), &this_cship_command());
    let before = snapshot(home.path());

    let (stdout, code) = run_doctor(home.path());

    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("ok    Claude Code: runs cship"), "{stdout}");
    assert!(
        stdout.contains(&format!(
            ", this binary (cship {})",
            env!("CARGO_PKG_VERSION")
        )),
        "{stdout}"
    );
    assert!(stdout.contains("ok    Codex CLI: "), "{stdout}");
    assert!(stdout.contains("ok    Antigravity CLI: "), "{stdout}");
    assert_eq!(stdout.matches("not found, skipped").count(), 2, "{stdout}");
    assert!(stdout.contains("ok    no unknown keys"), "{stdout}");
    assert!(
        stdout.contains("ok    layout: `lines` has 1 row"),
        "{stdout}"
    );
    assert!(stdout.contains("0 failed, 0 warnings."), "{stdout}");
    assert_eq!(snapshot(home.path()), before, "doctor writes no file");
}

#[test]
fn test_doctor_status_line_running_another_command_fails() {
    let home = doctor_home();
    claude_status_line(home.path(), "starship statusline");

    let (stdout, code) = run_doctor(home.path());

    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("warn  Claude Code: status line runs \"starship statusline\", not cship"),
        "{stdout}"
    );
    assert!(
        stdout.contains(r#"fix: set "statusLine": {"type": "command", "command": "cship"}"#),
        "{stdout}"
    );
    assert!(
        stdout.contains("fail  no host runs cship as its status line"),
        "{stdout}"
    );
}

#[test]
fn test_doctor_status_line_not_set_fails() {
    let home = doctor_home();
    write_in(home.path(), ".claude/settings.json", r#"{"model":"opus"}"#);

    let (stdout, code) = run_doctor(home.path());

    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("warn  Claude Code: no cship status line set in"),
        "{stdout}"
    );
    assert!(stdout.contains("1 failed, 1 warning."), "{stdout}");
}

#[test]
fn test_doctor_with_no_host_files_fails() {
    let home = doctor_home();

    let (stdout, code) = run_doctor(home.path());

    assert_eq!(code, 1, "{stdout}");
    assert_eq!(stdout.matches("not found, skipped").count(), 3, "{stdout}");
    assert!(
        stdout.contains("fail  no host runs cship as its status line"),
        "{stdout}"
    );
}

#[test]
fn test_doctor_bare_cship_missing_from_path_fails() {
    let home = doctor_home();
    claude_status_line(home.path(), "cship --config ~/.config/cship.toml");

    let (stdout, code) = run_doctor(home.path());

    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("ok    Claude Code: runs cship"), "{stdout}");
    assert!(
        stdout.contains("fail  Claude Code binary: \"cship\" is not on PATH"),
        "{stdout}"
    );
}

#[test]
fn test_doctor_codex_and_antigravity_wired_to_cship_pass() {
    let home = doctor_home();
    // A TOML literal string keeps a Windows path's backslashes as they are.
    write_in(
        home.path(),
        "codex-home/config.toml",
        &format!(
            "[tui]\nstatus_line_provider = {{ server = \"cship\", tool = \"statusline\" }}\n\n[mcp_servers.cship]\ncommand = '{}'\nargs = [\"codex-mcp\"]\n",
            env!("CARGO_BIN_EXE_cship")
        ),
    );
    let agy = serde_json::json!({
        "statusLine": {"type": "command", "command": this_cship_command()}
    });
    write_in(
        home.path(),
        ".gemini/antigravity-cli/settings.json",
        &agy.to_string(),
    );

    let (stdout, code) = run_doctor(home.path());

    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("ok    Codex CLI: runs cship"), "{stdout}");
    assert!(
        stdout.contains("ok    Antigravity CLI: runs cship"),
        "{stdout}"
    );
    assert_eq!(
        stdout.matches(", this binary (cship ").count(),
        2,
        "{stdout}"
    );
    assert!(stdout.contains("ok    Claude Code: "), "{stdout}");
}

#[test]
fn test_doctor_codex_provider_for_another_server_warns() {
    let home = doctor_home();
    claude_status_line(home.path(), &this_cship_command());
    write_in(
        home.path(),
        "codex-home/config.toml",
        "[tui]\nstatus_line_provider = { server = \"other\", tool = \"line\" }\n",
    );

    let (stdout, code) = run_doctor(home.path());

    assert_eq!(code, 0, "{stdout}");
    assert!(
        stdout.contains("warn  Codex CLI: status line runs MCP server \"other\", not cship"),
        "{stdout}"
    );
    assert!(stdout.contains("fix: run `cship codex-setup`"), "{stdout}");
}

#[test]
fn test_doctor_misspelled_config_key_suggests_the_closest_key() {
    let home = doctor_home();
    claude_status_line(home.path(), &this_cship_command());
    write_in(
        home.path(),
        ".config/cship.toml",
        "[cship]\nlines = [\"$cship.context_bar\"]\n\n[cship.context_bar]\nwidht = 20\n",
    );

    let (stdout, code) = run_doctor(home.path());

    assert_eq!(code, 0, "an unknown key warns: {stdout}");
    assert!(
        stdout.contains("warn  unknown key cship.context_bar.widht, which cship ignores"),
        "{stdout}"
    );
    assert!(stdout.contains("fix: did you mean `width`?"), "{stdout}");
    assert!(stdout.contains("cship.toml (cship.toml)"), "{stdout}");
}

#[test]
fn test_doctor_config_without_layout_fails() {
    let home = doctor_home();
    claude_status_line(home.path(), &this_cship_command());
    write_in(
        home.path(),
        ".config/cship.toml",
        "[cship.model]\nstyle = \"bold\"\n",
    );

    let (stdout, code) = run_doctor(home.path());

    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("fail  no `lines` or `format` set under [cship]"),
        "{stdout}"
    );
}

#[test]
fn test_doctor_invalid_config_toml_fails() {
    let home = doctor_home();
    claude_status_line(home.path(), &this_cship_command());
    write_in(home.path(), ".config/cship.toml", "[cship\nlines = 1\n");

    let (stdout, code) = run_doctor(home.path());

    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("fail  not valid TOML: "), "{stdout}");
}

#[test]
fn test_doctor_usage_limits_stdin_only_needs_no_token() {
    let home = doctor_home();
    claude_status_line(home.path(), &this_cship_command());
    write_in(
        home.path(),
        ".config/cship.toml",
        "[cship]\nlines = [\"$cship.usage_limits\"]\n\n[cship.usage_limits]\nstdin_only = true\n",
    );

    let (stdout, code) = run_doctor(home.path());

    assert_eq!(code, 0, "{stdout}");
    assert!(
        stdout.contains("ok    skipped: usage_limits has stdin_only = true"),
        "{stdout}"
    );
}

/// On Linux and Windows the token is read from `.credentials.json` in
/// `CLAUDE_CONFIG_DIR`, so the check runs against a file in the temp home. On
/// macOS it would read the real Keychain, so this test does not run there.
#[cfg(not(target_os = "macos"))]
#[test]
fn test_doctor_finds_usage_limits_token_without_printing_it() {
    let home = doctor_home();
    let settings = serde_json::json!({
        "statusLine": {"type": "command", "command": this_cship_command()}
    });
    write_in(
        home.path(),
        "claude-config/settings.json",
        &settings.to_string(),
    );
    write_in(
        home.path(),
        ".config/cship.toml",
        "[cship]\nlines = [\"$cship.usage_limits\"]\n",
    );
    let token = "sk-ant-oat01-doctor-test-secret";
    write_in(
        home.path(),
        "claude-config/.credentials.json",
        &serde_json::json!({"claudeAiOauth": {"accessToken": token}}).to_string(),
    );

    let out = cship()
        .arg("doctor")
        .current_dir(home.path())
        .env("CLAUDE_HOME", home.path())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("CLAUDE_CONFIG_DIR", home.path().join("claude-config"))
        .env("CSHIP_MANAGED_SETTINGS", managed_settings(home.path()))
        .env("CODEX_HOME", home.path().join("codex-home"))
        .env("PATH", home.path().join("empty-bin"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains("ok    OAuth token found (needed by $cship.usage_limits)"),
        "{stdout}"
    );
    assert!(!stdout.contains("doctor-test-secret"), "{stdout}");
    assert!(!stderr.contains("doctor-test-secret"), "{stderr}");
}

#[test]
fn test_doctor_reads_claude_config_dir() {
    let home = doctor_home();
    let settings = serde_json::json!({
        "statusLine": {"type": "command", "command": this_cship_command()}
    });
    write_in(
        home.path(),
        "alt-claude/settings.json",
        &settings.to_string(),
    );
    let alt = home.path().join("alt-claude");

    let (stdout, code) = run_doctor_with(home.path(), Some(&alt));

    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("ok    Claude Code: runs cship"), "{stdout}");
    assert!(stdout.contains("alt-claude"), "{stdout}");
}

// ── #275: `cship doctor` reads project settings ────────────────────────────

/// Write `<home>/project/.claude/<file>` with a `statusLine` running `command`.
fn project_status_line(home: &std::path::Path, file: &str, command: &str) {
    let settings = serde_json::json!({
        "statusLine": {"type": "command", "command": command}
    });
    write_in(
        home,
        &format!("project/.claude/{file}"),
        &settings.to_string(),
    );
}

#[test]
fn test_doctor_cship_only_in_project_settings_passes() {
    let home = doctor_home();
    project_status_line(home.path(), "settings.json", &this_cship_command());
    let before = snapshot(home.path());

    let (stdout, code) = run_doctor_from(home.path(), &home.path().join("project"), None);

    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("ok    Claude Code: runs cship"), "{stdout}");
    assert!(stdout.contains("0 failed, 0 warnings."), "{stdout}");
    assert_eq!(snapshot(home.path()), before, "doctor writes no file");
}

#[test]
fn test_doctor_project_local_settings_override_the_user_cship_entry() {
    let home = doctor_home();
    claude_status_line(home.path(), &this_cship_command());
    project_status_line(home.path(), "settings.local.json", "starship statusline");

    let (stdout, code) = run_doctor_from(home.path(), &home.path().join("project"), None);

    assert_eq!(code, 1, "{stdout}");
    let warning = stdout
        .lines()
        .find(|l| l.contains("warn  Claude Code: status line runs \"starship statusline\""))
        .unwrap_or_else(|| panic!("{stdout}"));
    assert!(warning.contains("overrides the cship entry in"), "{stdout}");
    assert!(warning.contains("settings.local.json"), "{stdout}");
    assert!(
        stdout.contains("fix: see the Claude Code warning above"),
        "{stdout}"
    );
    assert!(!stdout.contains("run the installer"), "{stdout}");
    let user = std::path::Path::new(".claude").join("settings.json");
    assert!(
        warning.contains(&home.path().join(user).display().to_string()),
        "{stdout}"
    );
    assert!(
        !stdout.contains("ok    Claude Code: runs cship"),
        "{stdout}"
    );
}

#[test]
fn test_doctor_from_a_project_subdirectory_reports_each_settings_file() {
    let home = doctor_home();
    claude_status_line(home.path(), "starship statusline");
    project_status_line(home.path(), "settings.json", "starship statusline");
    project_status_line(home.path(), "settings.local.json", &this_cship_command());
    let subdir = home.path().join("project/src/deep");
    std::fs::create_dir_all(&subdir).unwrap();

    let (stdout, code) = run_doctor_from(home.path(), &subdir, None);

    assert_eq!(code, 0, "{stdout}");
    let used = stdout
        .lines()
        .find(|l| l.contains("ok    Claude Code: runs cship"))
        .unwrap_or_else(|| panic!("{stdout}"));
    assert!(used.contains("settings.local.json"), "{stdout}");
    assert!(used.contains("Claude Code uses this one"), "{stdout}");
    assert_eq!(
        stdout.matches("not used, a higher-priority file").count(),
        2,
        "{stdout}"
    );
}

#[test]
fn test_doctor_managed_settings_override_is_reported_with_the_admin_fix() {
    let home = doctor_home();
    claude_status_line(home.path(), &this_cship_command());
    write_in(
        home.path(),
        "managed/managed-settings.json",
        &serde_json::json!({"statusLine": {"type": "command", "command": "corp-line"}}).to_string(),
    );

    let (stdout, code) = run_doctor(home.path());

    assert_eq!(code, 1, "{stdout}");
    let warning = stdout
        .lines()
        .find(|l| l.contains("warn  Claude Code: status line runs \"corp-line\""))
        .unwrap_or_else(|| panic!("{stdout}"));
    assert!(warning.contains("managed-settings.json"), "{stdout}");
    assert!(warning.contains("overrides the cship entry in"), "{stdout}");
    assert!(stdout.contains("ask your administrator"), "{stdout}");
    assert!(!stdout.contains("run the installer"), "{stdout}");
}

// ── Native git branch ($cship.git_branch) ────────────────────────────────

/// Session JSON whose `workspace.current_dir` and `cwd` are `dir`.
fn git_session_json(dir: &std::path::Path) -> String {
    let d = dir.to_str().unwrap().replace('\\', "\\\\");
    format!(
        r#"{{"session_id":"git","cwd":"{d}","version":"1.0","model":{{"id":"claude-opus-4-6","display_name":"Opus"}},"workspace":{{"current_dir":"{d}","project_dir":"{d}"}},"cost":{{"total_cost_usd":0.0}}}}"#
    )
}

/// Renders `dir` with `config` (a whole `cship.toml`) and returns stdout.
fn render_git_branch(dir: &std::path::Path, config: &str) -> String {
    let cfg_dir = tempfile::tempdir().unwrap();
    let cfg_path = cfg_dir.path().join("cship.toml");
    std::fs::write(&cfg_path, config).unwrap();
    let output = cship()
        .args(["--config", cfg_path.to_str().unwrap()])
        .write_stdin(git_session_json(dir))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// A repository made by hand: `root/.git/HEAD` holds `head`. No `git` binary needed.
fn fake_repo(head: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join(".git/HEAD"), head).unwrap();
    dir
}

const GIT_BRANCH_LINE: &str = "[cship]\nlines = [\"$cship.model $cship.git_branch\"]\n";

#[test]
fn test_git_branch_renders_branch_with_default_symbol_and_style() {
    let repo = fake_repo("ref: refs/heads/feature/x\n");
    let nested = repo.path().join("src/app");
    std::fs::create_dir_all(&nested).unwrap();
    assert_eq!(
        render_git_branch(&nested, GIT_BRANCH_LINE),
        "Opus \x1b[1;35m⎇ feature/x\x1b[0m\n"
    );
}

#[test]
fn test_git_branch_detached_head_uses_detached_format() {
    let repo = fake_repo("89abcdef0123456789abcdef0123456789abcdef\n");
    let config = format!(
        "{GIT_BRANCH_LINE}\n[cship.git_branch]\nstyle = \"\"\ndetached_format = \"[$symbol$branch](green) detached\"\n"
    );
    assert_eq!(
        render_git_branch(repo.path(), &config),
        "Opus \x1b[32m⎇ 89abcde\x1b[0m detached\n"
    );
}

#[test]
fn test_git_branch_follows_worktree_gitdir_file() {
    let root = tempfile::tempdir().unwrap();
    let gitdir = root.path().join("main/.git/worktrees/wt");
    std::fs::create_dir_all(&gitdir).unwrap();
    std::fs::write(gitdir.join("HEAD"), "ref: refs/heads/wt-274\n").unwrap();
    let wt = root.path().join("wt");
    std::fs::create_dir(&wt).unwrap();
    std::fs::write(wt.join(".git"), "gitdir: ../main/.git/worktrees/wt\n").unwrap();
    let config = format!(
        "{GIT_BRANCH_LINE}\n[cship.git_branch]\nsymbol = \"on \"\nstyle = \"\"\ntruncation_length = 4\ntruncation_symbol = \"~\"\n"
    );
    assert_eq!(render_git_branch(&wt, &config), "Opus on wt-2~\n");
}

#[test]
fn test_git_branch_outside_repo_renders_nothing() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(render_git_branch(dir.path(), GIT_BRANCH_LINE), "Opus \n");
}

#[test]
fn test_git_branch_disabled_renders_nothing() {
    let repo = fake_repo("ref: refs/heads/main\n");
    let config = format!("{GIT_BRANCH_LINE}\n[cship.git_branch]\ndisabled = true\n");
    assert_eq!(render_git_branch(repo.path(), &config), "Opus \n");
}

// ── cship share ──────────────────────────────────────────────────────────

/// The link for `tests/fixtures/share_starship.toml`. The docs tests decode the
/// same file with the playground's decoder.
fn share_url() -> String {
    let url = std::fs::read_to_string("tests/fixtures/share_url.txt").unwrap();
    format!("{}\n", url.trim_end())
}

#[test]
fn test_share_prints_the_exact_link_and_names_unsupported_modules() {
    cship()
        .args(["share", "--config", "tests/fixtures/share_starship.toml"])
        .assert()
        .success()
        .stdout(share_url())
        .stderr(
            "note: the playground can't render $directory, $cship.git_branch, so they stay empty there\n",
        );
}

#[test]
fn test_share_finds_the_config_from_the_current_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        "tests/fixtures/share_starship.toml",
        dir.path().join("starship.toml"),
    )
    .unwrap();
    let child = dir.path().join("child");
    std::fs::create_dir(&child).unwrap();
    cship()
        .arg("share")
        .current_dir(&child)
        .assert()
        .success()
        .stdout(share_url());
}

#[test]
fn test_share_prints_no_note_when_every_module_renders() {
    cship()
        .args(["share", "--config", "tests/fixtures/minimal.toml"])
        .assert()
        .success()
        .stdout(predicate::str::starts_with(
            "https://cship.dev/playground#config=",
        ))
        .stderr("");
}

#[test]
fn test_share_without_a_config_exits_one() {
    let dir = tempfile::tempdir().unwrap();
    cship()
        .arg("share")
        .current_dir(dir.path())
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("no config file found"));
}

#[test]
fn test_share_with_a_config_that_does_not_parse_exits_one() {
    cship()
        .args(["share", "--config", "tests/fixtures/malformed.toml"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("malformed TOML"));
}
