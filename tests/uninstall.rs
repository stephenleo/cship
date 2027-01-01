//! `cship uninstall`.

mod common;
use common::{cship, read_json, run_uninstall, run_uninstall_in, write_in};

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

const CSHIP_SETTINGS: &str =
    r#"{"model":"opus","statusLine":{"type":"command","command":"cship"}}"#;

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
