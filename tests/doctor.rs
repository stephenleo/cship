//! `cship doctor`.

mod common;
// `cship` and `managed_settings` are called by path in the one test that
// does not build on macOS, so the import list has no unused name there.
use common::{doctor_home, run_doctor, run_doctor_from, run_doctor_with, write_in};

// ── #268: `cship doctor` ───────────────────────────────────────────────────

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

    let out = common::cship()
        .arg("doctor")
        .current_dir(home.path())
        .env("CLAUDE_HOME", home.path())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("CLAUDE_CONFIG_DIR", home.path().join("claude-config"))
        .env(
            "CSHIP_MANAGED_SETTINGS",
            common::managed_settings(home.path()),
        )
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
