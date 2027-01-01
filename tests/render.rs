//! The rendering pipeline and layout (rows, format strings, `$fill`), plus
//! end-to-end tests for the vim, agent, effort, session, workspace and
//! git_branch modules. A new native module's end-to-end tests go here.

use predicates::prelude::*;

mod common;
use common::cship;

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
