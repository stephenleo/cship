//! `cship uninstall`: removes the binary, the cship status line from each
//! agent's config, and the cache dirs.
//!
//! The agent configs are the ones the installers write:
//!
//! - Claude Code: `statusLine` in `~/.claude/settings.json`, and in
//!   `$CLAUDE_CONFIG_DIR/settings.json` when set (`/cship:setup` writes there)
//! - Antigravity CLI: `statusLine` in `~/.gemini/antigravity-cli/settings.json`
//! - Codex: `[mcp_servers.cship]` and `tui.status_line_provider` in
//!   `$CODEX_HOME/config.toml` (default `~/.codex/config.toml`), the entries
//!   `cship codex-setup` adds
//!
//! Each entry is removed only when it runs cship, so a status line set up for
//! another tool is kept. The `features.tui_extensions_statusline` flag that
//! `codex-setup` also writes is left alone, since other status line providers
//! need it too.
//!
//! Intentionally leaves `[cship.*]` sections in `starship.toml` intact (FR44).

use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Table, Value};

use crate::codex::setup::{
    SERVER_NAME, command_line_runs_cship, default_codex_home, is_cship_program, replace_file,
    write_config,
};

pub fn run() {
    let home = match crate::platform::home_dir() {
        Some(h) => h,
        None => {
            println!("Cannot determine home directory; set CLAUDE_HOME. Aborting uninstall.");
            return;
        }
    };
    remove_binary(&home);
    remove_statusline_from_settings(&home);
    // The installers write to `~/.claude` even when `CLAUDE_CONFIG_DIR` is set;
    // `/cship:setup` writes to `CLAUDE_CONFIG_DIR`. A relative or symlinked
    // value can name `~/.claude` itself, which is cleaned once.
    let config_dir = crate::platform::claude_config_dir_in(&home);
    let default_dir = home.join(".claude");
    if config_dir != default_dir && !crate::platform::same_file(&config_dir, &default_dir) {
        remove_cship_statusline(&config_dir.join("settings.json"));
    }
    remove_statusline_from_antigravity(&home);
    remove_codex_config(&codex_home(&home), crate::clock::now_epoch());
    remove_cache_directories(&home);
}

fn remove_binary(home: &Path) {
    #[cfg(not(target_os = "windows"))]
    let candidates = vec![home.join(".local/bin/cship"), home.join(".cargo/bin/cship")];
    #[cfg(target_os = "windows")]
    let candidates = {
        let mut v: Vec<std::path::PathBuf> = Vec::new();
        match std::env::var("LOCALAPPDATA") {
            Ok(local_app_data) => {
                v.push(
                    std::path::Path::new(&local_app_data)
                        .join("Programs")
                        .join("cship")
                        .join("cship.exe"),
                );
            }
            Err(_) => {
                tracing::warn!(
                    "LOCALAPPDATA env var not set; skipping %LOCALAPPDATA%\\Programs\\cship\\cship.exe candidate"
                );
            }
        }
        v.push(home.join(".cargo/bin/cship.exe"));
        v.push(home.join(r".local\bin\cship.exe"));
        v
    };
    for bin in candidates {
        if bin.exists() {
            match std::fs::remove_file(&bin) {
                Ok(()) => println!("Removed: {}", bin.display()),
                Err(e) => println!("Could not remove {}: {e}", bin.display()),
            }
        } else {
            println!("Binary not found at {}, skipping.", bin.display());
        }
    }
}

/// Claude Code's `~/.claude/settings.json`, which holds its `statusLine`.
pub(crate) fn claude_settings_path(home: &Path) -> PathBuf {
    home.join(".claude").join("settings.json")
}

/// Antigravity CLI's `~/.gemini/antigravity-cli/settings.json`, which takes the
/// same `statusLine` entry as Claude Code.
pub(crate) fn antigravity_settings_path(home: &Path) -> PathBuf {
    home.join(".gemini")
        .join("antigravity-cli")
        .join("settings.json")
}

/// Codex's home directory: `$CODEX_HOME`, else `<home>/.codex`.
pub(crate) fn codex_home(home: &Path) -> PathBuf {
    default_codex_home().unwrap_or_else(|| home.join(".codex"))
}

fn remove_statusline_from_settings(home: &Path) {
    remove_cship_statusline(&claude_settings_path(home));
}

fn remove_statusline_from_antigravity(home: &Path) {
    remove_cship_statusline(&antigravity_settings_path(home));
}

/// Remove `statusLine` from the JSON settings file at `path` when its
/// `command` runs cship. Any other `statusLine` is kept and reported.
fn remove_cship_statusline(path: &Path) {
    if !path.exists() {
        println!("{} not found, skipping.", path.display());
        return;
    }
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            println!("Could not read {}: {e}", path.display());
            return;
        }
    };
    let mut map: serde_json::Map<String, serde_json::Value> = match serde_json::from_str(&raw) {
        Ok(m) => m,
        Err(e) => {
            println!("Could not parse {}: {e}", path.display());
            return;
        }
    };
    let Some(status_line) = map.get("statusLine") else {
        println!("\"statusLine\" not found in {}, skipping.", path.display());
        return;
    };
    let command = status_line
        .get("command")
        .and_then(serde_json::Value::as_str);
    match command {
        Some(cmd) if command_line_runs_cship(cmd) => {}
        _ => {
            println!(
                "Kept \"statusLine\" in {}: it runs {}, not cship.",
                path.display(),
                command.map_or_else(|| "no command".to_string(), |c| format!("{c:?}"))
            );
            return;
        }
    }
    map.remove("statusLine");
    let updated = match serde_json::to_string_pretty(&map) {
        Ok(s) => s,
        Err(e) => {
            println!("Could not serialize {}: {e}", path.display());
            return;
        }
    };
    match replace_file(
        path,
        Some(&raw),
        &(updated + "\n"),
        crate::clock::now_epoch(),
    ) {
        Ok(backup) => {
            let backup = backup.map_or_else(String::new, |b| format!(" (backup: {})", b.display()));
            println!("Removed \"statusLine\" from {}{backup}", path.display());
        }
        Err(e) => println!("Could not update {}: {e}", path.display()),
    }
}

/// Undo `cship codex-setup` in `<codex_home>/config.toml`: remove
/// `[mcp_servers.cship]` when it runs cship and `tui.status_line_provider`
/// when it points at the `cship` server. Comments and formatting are kept, and
/// the file is backed up as `config.toml.cship-backup-<now>` before it changes.
fn remove_codex_config(codex_home: &Path, now: u64) {
    let path = codex_home.join("config.toml");
    let original = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            println!("{} not found, skipping.", path.display());
            return;
        }
        Err(e) => {
            println!("Could not read {}: {e}", path.display());
            return;
        }
    };
    let mut doc: DocumentMut = match original.parse() {
        Ok(doc) => doc,
        Err(e) => {
            println!("Could not parse {}: {e}", path.display());
            return;
        }
    };
    let (removed, kept) = remove_codex_entries(&mut doc);
    for (key, reason) in &kept {
        println!("Kept {key} in {}: {reason}.", path.display());
    }
    if removed.is_empty() {
        if kept.is_empty() {
            println!("No cship entries found in {}, skipping.", path.display());
        }
        return;
    }
    match write_config(codex_home, Some(&original), &doc, now) {
        Ok(backup) => {
            let backup = backup.map_or_else(String::new, |b| format!(" (backup: {})", b.display()));
            println!(
                "Removed {} from {}{backup}",
                removed.join(" and "),
                path.display()
            );
        }
        Err(e) => println!("Could not update {}: {e}", path.display()),
    }
}

/// Remove cship's Codex entries from `doc`. Returns the keys removed and, for
/// entries left in place because they are not cship's, a note saying why.
fn remove_codex_entries(doc: &mut DocumentMut) -> (Vec<String>, Vec<(String, String)>) {
    let mut removed = Vec::new();
    let mut kept = Vec::new();
    let root = doc.as_table_mut();

    // [mcp_servers.cship]
    if let Some(servers) = root
        .get_mut("mcp_servers")
        .and_then(Item::as_table_like_mut)
        && let Some(server) = servers.get(SERVER_NAME)
    {
        let command = server
            .as_table_like()
            .and_then(|t| t.get("command"))
            .and_then(Item::as_str);
        match command {
            Some(cmd) if is_cship_program(cmd) => {
                servers.remove(SERVER_NAME);
                removed.push(format!("mcp_servers.{SERVER_NAME}"));
            }
            _ => kept.push((
                format!("mcp_servers.{SERVER_NAME}"),
                format!(
                    "it runs {}, not cship",
                    command.map_or_else(|| "no command".to_string(), |c| format!("{c:?}"))
                ),
            )),
        }
        remove_if_emptied(root, "mcp_servers");
    }

    // [tui] status_line_provider = { server = "cship", tool = "statusline" }
    // It is removed only when no other program is left serving as `cship`:
    // when the user's own MCP server is named `cship`, the provider that
    // selects it is theirs too.
    let own_cship_server = kept.iter().any(|(key, _)| key.starts_with("mcp_servers."));
    if let Some(tui) = root.get_mut("tui").and_then(Item::as_table_like_mut)
        && let Some(provider) = tui.get("status_line_provider")
    {
        let server = provider
            .as_table_like()
            .and_then(|t| t.get("server"))
            .and_then(Item::as_str);
        if server == Some(SERVER_NAME) && !own_cship_server {
            tui.remove("status_line_provider");
            removed.push("tui.status_line_provider".to_string());
        } else if server == Some(SERVER_NAME) {
            kept.push((
                "tui.status_line_provider".to_string(),
                format!("it selects the kept mcp_servers.{SERVER_NAME}"),
            ));
        } else {
            kept.push((
                "tui.status_line_provider".to_string(),
                format!(
                    "it selects {}, not cship",
                    server.map_or_else(|| "no server".to_string(), |s| format!("server {s:?}"))
                ),
            ));
        }
        remove_if_emptied(root, "tui");
    }

    (removed, kept)
}

/// Drop the table at `key` when removing cship's entry left it empty, so no
/// bare `[tui]` header stays behind. A table with a comment above its header
/// is kept, since dropping it would drop the comment too.
fn remove_if_emptied(root: &mut Table, key: &str) {
    let empty = match root.get(key) {
        Some(Item::Table(t)) => {
            t.is_empty()
                && !t
                    .decor()
                    .prefix()
                    .and_then(|p| p.as_str())
                    .is_some_and(|p| p.contains('#'))
        }
        Some(Item::Value(Value::InlineTable(t))) => t.is_empty(),
        _ => false,
    };
    if empty {
        root.remove(key);
    }
}

fn remove_cache_directories(home: &Path) {
    let projects = home.join(".claude/projects");
    if !projects.exists() {
        println!("No .claude/projects directory found, skipping cache cleanup.");
        return;
    }
    // Walk one level deep: ~/.claude/projects/{hash}/cship/
    let Ok(entries) = std::fs::read_dir(&projects) else {
        println!("Could not read .claude/projects directory, skipping cache cleanup.");
        return;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let cache_dir = entry.path().join("cship");
        if cache_dir.is_dir() && std::fs::remove_dir_all(&cache_dir).is_ok() {
            removed += 1;
        }
    }
    if removed > 0 {
        println!(
            "Removed {removed} cship cache director{}.",
            if removed == 1 { "y" } else { "ies" }
        );
    } else {
        println!("No cship cache directories found, skipping.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Shared with the platform tests, which also mutate HOME / CLAUDE_HOME.
    use crate::platform::TEST_ENV_LOCK as HOME_MUTEX;

    fn with_tempdir<F: FnOnce(&std::path::Path)>(f: F) {
        let _guard = HOME_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        f(dir.path());
    }

    #[test]
    fn test_remove_binary_present() {
        with_tempdir(|home| {
            let bin_name = if cfg!(target_os = "windows") {
                "cship.exe"
            } else {
                "cship"
            };

            let local_bin = home.join(".local/bin");
            std::fs::create_dir_all(&local_bin).unwrap();
            let local_path = local_bin.join(bin_name);
            std::fs::write(&local_path, b"fake binary").unwrap();

            let cargo_bin = home.join(".cargo/bin");
            std::fs::create_dir_all(&cargo_bin).unwrap();
            let cargo_path = cargo_bin.join(bin_name);
            std::fs::write(&cargo_path, b"fake binary").unwrap();

            // On Windows, also test the LOCALAPPDATA candidate path
            #[cfg(target_os = "windows")]
            let (tmp_local, localappdata_bin_path) = {
                let tmp = tempfile::tempdir().unwrap();
                let programs_dir = tmp.path().join("Programs").join("cship");
                std::fs::create_dir_all(&programs_dir).unwrap();
                let bin_path = programs_dir.join("cship.exe");
                std::fs::write(&bin_path, b"fake binary").unwrap();
                // Point LOCALAPPDATA to our temp dir so remove_binary finds it
                // SAFETY: guarded by HOME_MUTEX; no other threads read LOCALAPPDATA concurrently.
                unsafe { std::env::set_var("LOCALAPPDATA", tmp.path()) };
                (tmp, bin_path)
            };

            remove_binary(home);

            assert!(!local_path.exists());
            assert!(!cargo_path.exists());

            #[cfg(target_os = "windows")]
            {
                assert!(
                    !localappdata_bin_path.exists(),
                    "LOCALAPPDATA binary should be removed on Windows"
                );
                // SAFETY: guarded by HOME_MUTEX; no other threads read LOCALAPPDATA concurrently.
                unsafe { std::env::remove_var("LOCALAPPDATA") };
                drop(tmp_local);
            }
        });
    }

    #[test]
    fn test_remove_binary_absent() {
        with_tempdir(|home| {
            // No binary created, should not panic
            remove_binary(home);
        });
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn test_remove_statusline_present() {
        with_tempdir(|home| {
            let claude_dir = home.join(".claude");
            std::fs::create_dir_all(&claude_dir).unwrap();
            let settings_path = claude_dir.join("settings.json");
            std::fs::write(
                &settings_path,
                r#"{"statusLine":{"type":"command","command":"cship"},"otherKey":"value"}"#,
            )
            .unwrap();
            remove_statusline_from_settings(home);
            let content = std::fs::read_to_string(&settings_path).unwrap();
            let parsed: serde_json::Value = serde_json::from_str(&content).unwrap();
            assert!(
                parsed.get("statusLine").is_none(),
                "statusLine key should be removed"
            );
            assert_eq!(
                parsed.get("otherKey").and_then(|v| v.as_str()),
                Some("value"),
                "other keys should be preserved"
            );
        });
    }

    #[test]
    fn test_remove_statusline_absent_key() {
        with_tempdir(|home| {
            let claude_dir = home.join(".claude");
            std::fs::create_dir_all(&claude_dir).unwrap();
            let settings_path = claude_dir.join("settings.json");
            let original = r#"{"otherKey":"value"}"#;
            std::fs::write(&settings_path, original).unwrap();
            remove_statusline_from_settings(home);
            // File should still be parseable and unchanged in content
            let content = std::fs::read_to_string(&settings_path).unwrap();
            let parsed: serde_json::Value = serde_json::from_str(&content).unwrap();
            assert!(parsed.get("statusLine").is_none());
            assert_eq!(
                parsed.get("otherKey").and_then(|v| v.as_str()),
                Some("value")
            );
        });
    }

    #[test]
    fn test_remove_statusline_no_file() {
        with_tempdir(|home| {
            // No settings.json created, should not panic
            remove_statusline_from_settings(home);
        });
    }

    #[test]
    fn test_remove_statusline_malformed_json() {
        with_tempdir(|home| {
            let claude_dir = home.join(".claude");
            std::fs::create_dir_all(&claude_dir).unwrap();
            let settings_path = claude_dir.join("settings.json");
            std::fs::write(&settings_path, b"not valid json {{{").unwrap();
            // Should not panic
            remove_statusline_from_settings(home);
        });
    }

    fn write_file(path: &std::path::Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn test_command_line_runs_cship() {
        for cmd in [
            "cship",
            "  cship  ",
            "cship --config /x/cship.toml",
            "/home/u/.local/bin/cship",
            "~/.cargo/bin/cship --config ~/.config/cship.toml",
            r"C:\Users\u\.local\bin\cship.exe",
            r#""C:\Program Files\cship\cship.exe" --config c.toml"#,
            "'/opt/my tools/cship' explain",
            "CShip.EXE",
        ] {
            assert!(command_line_runs_cship(cmd), "{cmd:?} runs cship");
        }
        for cmd in [
            "",
            "starship statusline",
            "/usr/bin/notcship",
            "cship-wrapper.sh",
            "/opt/cship/bin/other",
            "bash -c cship",
            "\"/opt/cship",
        ] {
            assert!(!command_line_runs_cship(cmd), "{cmd:?} does not run cship");
        }
    }

    #[test]
    fn test_remove_statusline_with_path_and_args() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write_file(
            &path,
            r#"{"theme":"dark","statusLine":{"type":"command","command":"/home/u/.local/bin/cship --config /x.toml"},"model":"opus"}"#,
        );
        remove_cship_statusline(&path);
        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            parsed,
            serde_json::json!({"theme": "dark", "model": "opus"})
        );
    }

    #[test]
    fn test_statusline_removal_writes_a_backup() {
        with_tempdir(|home| {
            let original =
                r#"{"statusLine":{"type":"command","command":"cship"},"otherKey":"value"}"#;
            let agy = home.join(".gemini/antigravity-cli/settings.json");
            write_file(&agy, original);
            remove_statusline_from_antigravity(home);
            let dir = agy.parent().unwrap();
            let backups: Vec<_> = std::fs::read_dir(dir)
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with("settings.json.cship-backup-")
                })
                .collect();
            assert_eq!(backups.len(), 1);
            assert_eq!(
                std::fs::read_to_string(backups[0].path()).unwrap(),
                original
            );
            assert!(
                !std::fs::read_to_string(&agy)
                    .unwrap()
                    .contains("statusLine")
            );
        });
    }

    #[test]
    fn test_non_cship_statusline_is_kept() {
        with_tempdir(|home| {
            let original = r#"{"statusLine":{"type":"command","command":"starship statusline"},"otherKey":"value"}"#;
            let claude = home.join(".claude/settings.json");
            let agy = home.join(".gemini/antigravity-cli/settings.json");
            write_file(&claude, original);
            write_file(&agy, original);
            remove_statusline_from_settings(home);
            remove_statusline_from_antigravity(home);
            assert_eq!(std::fs::read_to_string(&claude).unwrap(), original);
            assert_eq!(std::fs::read_to_string(&agy).unwrap(), original);
        });
    }

    #[test]
    fn test_statusline_without_command_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let original = r#"{"statusLine":{"type":"static","text":"hi"}}"#;
        write_file(&path, original);
        remove_cship_statusline(&path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    }

    #[test]
    fn test_remove_antigravity_statusline() {
        with_tempdir(|home| {
            let path = home.join(".gemini/antigravity-cli/settings.json");
            write_file(
                &path,
                r#"{"statusLine":{"type":"command","command":"cship"},"ui":{"theme":"x"}}"#,
            );
            remove_statusline_from_antigravity(home);
            let parsed: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(parsed, serde_json::json!({"ui": {"theme": "x"}}));
        });
    }

    #[test]
    fn test_missing_agent_configs_are_skipped() {
        with_tempdir(|home| {
            remove_statusline_from_settings(home);
            remove_statusline_from_antigravity(home);
            let codex_home = home.join(".codex");
            remove_codex_config(&codex_home, 0);
            assert!(!home.join(".claude").exists(), "nothing created");
            assert!(!home.join(".gemini").exists(), "nothing created");
            assert!(!codex_home.exists(), "nothing created");
        });
    }

    /// Run the Codex step on `original` in a fresh temp dir and return the
    /// resulting config text and the dir.
    fn codex_on(original: &str) -> (String, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("config.toml"), original).unwrap();
        remove_codex_config(dir.path(), 1_700_000_000);
        let out = std::fs::read_to_string(dir.path().join("config.toml")).unwrap();
        (out, dir)
    }

    #[test]
    fn test_codex_removal_keeps_comments_and_unrelated_keys() {
        let original = "\
# my codex config
model = \"gpt-5.5\" # pinned

[features]
# needed on older Codex
tui_extensions_statusline = true
web_search = true

[tui]
animations = false # keep me
status_line_provider = { server = \"cship\", tool = \"statusline\" }

[mcp_servers.cship]
command = \"cship\"
args = [\"codex-mcp\"]

# another server
[mcp_servers.other]
command = \"other\"
";
        let (out, dir) = codex_on(original);
        let expected = "\
# my codex config
model = \"gpt-5.5\" # pinned

[features]
# needed on older Codex
tui_extensions_statusline = true
web_search = true

[tui]
animations = false # keep me

# another server
[mcp_servers.other]
command = \"other\"
";
        assert_eq!(out, expected);
        let backup = dir.path().join("config.toml.cship-backup-1700000000");
        assert_eq!(std::fs::read_to_string(backup).unwrap(), original);
        assert!(!dir.path().join("config.toml.cship-tmp").exists());
    }

    #[test]
    fn test_codex_removal_drops_tables_left_empty() {
        // What `cship codex-setup` writes into an empty config.
        let original = "[mcp_servers.cship]\ncommand = \"cship\"\nargs = [\"codex-mcp\"]\n\n[features]\ntui_extensions_statusline = true\n\n[tui]\nstatus_line_provider = { server = \"cship\", tool = \"statusline\" }\n";
        let (out, _dir) = codex_on(original);
        assert_eq!(out, "\n[features]\ntui_extensions_statusline = true\n");
    }

    #[test]
    fn test_codex_removal_handles_dotted_and_inline_tables() {
        let original = "tui.status_line_provider = { server = \"cship\", tool = \"statusline\" }\nmcp_servers = { cship = { command = \"/home/u/.local/bin/cship\", args = [\"codex-mcp\"] }, other = { command = \"x\" } }\n";
        let (out, _dir) = codex_on(original);
        let t: toml::Table = toml::from_str(&out).unwrap();
        assert!(t.get("tui").is_none(), "{out}");
        assert!(t["mcp_servers"].get("cship").is_none(), "{out}");
        assert_eq!(t["mcp_servers"]["other"]["command"].as_str(), Some("x"));
    }

    #[test]
    fn test_codex_non_cship_entries_are_kept() {
        let original = "[tui]\nstatus_line_provider = { server = \"work\", tool = \"usage\" }\n\n[mcp_servers.cship]\ncommand = \"/opt/other-tool\"\nargs = [\"serve\"]\n";
        let (out, dir) = codex_on(original);
        assert_eq!(out, original, "file untouched");
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no backup when nothing changes"
        );
    }

    #[test]
    fn test_codex_provider_kept_for_users_own_cship_server() {
        let original = "[tui]\nstatus_line_provider = { server = \"cship\", tool = \"statusline\" }\n\n[mcp_servers.cship]\ncommand = \"node\"\nargs = [\"my-server.js\"]\n";
        let (out, dir) = codex_on(original);
        assert_eq!(out, original, "file untouched");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn test_codex_invalid_toml_is_left_alone() {
        let (out, dir) = codex_on("[tui\nbroken");
        assert_eq!(out, "[tui\nbroken");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn test_remove_cache_dirs_present() {
        with_tempdir(|home| {
            let hash_dir = home.join(".claude/projects/abc123def456");
            let cache_dir = hash_dir.join("cship");
            std::fs::create_dir_all(&cache_dir).unwrap();
            std::fs::write(cache_dir.join("transcript-starship-git_branch"), b"data").unwrap();
            assert!(cache_dir.exists());
            remove_cache_directories(home);
            assert!(!cache_dir.exists(), "cship cache dir should be removed");
        });
    }

    #[test]
    fn test_remove_cache_dirs_absent() {
        with_tempdir(|home| {
            // No .claude/projects directory, should not panic
            remove_cache_directories(home);
        });
    }

    #[test]
    fn test_run_with_empty_home_does_not_panic() {
        let _guard = HOME_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: guarded by HOME_MUTEX; no other threads read these env vars concurrently.
        unsafe {
            std::env::set_var("HOME", "");
            std::env::set_var("USERPROFILE", "");
            std::env::set_var("CLAUDE_HOME", "");
        };
        // Should print message and return, not panic or touch root paths
        run();
        // Restore to avoid poisoning other tests
        // SAFETY: guarded by HOME_MUTEX; no other threads read CLAUDE_HOME concurrently.
        unsafe { std::env::remove_var("CLAUDE_HOME") };
    }
}
