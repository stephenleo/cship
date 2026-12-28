//! `cship codex-setup`: register cship as Codex's status line provider.
//!
//! Merges three settings into Codex's `config.toml` (`$CODEX_HOME/config.toml`,
//! default `~/.codex/config.toml`), touching only keys that are not set yet:
//!
//! ```toml
//! [mcp_servers.cship]
//! command = "cship"
//! args = ["codex-mcp"]
//!
//! [features]
//! tui_extensions_statusline = true
//!
//! [tui]
//! status_line_provider = { server = "cship", tool = "statusline" }
//! ```
//!
//! Codex 0.178.0 and later turn custom status lines on by default. Older
//! releases (from 0.171.0) need the `features` flag, which their
//! `/experimental` menu does not always persist, and writing it is harmless on
//! newer ones, so setup adds it for every version. Editing goes through
//! `toml_edit`, so the user's comments, ordering and formatting survive,
//! existing tables are extended rather than duplicated, and inline tables or
//! dotted keys are handled. A user's existing values, including a different
//! `status_line_provider` or an `mcp_servers.cship` that runs another binary,
//! are never overwritten; they are reported as warnings instead. The original
//! file is backed up before the first change. The installers call this after
//! detecting Codex.

use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, InlineTable, Item, Table, TableLike, value};

pub(crate) const SERVER_NAME: &str = "cship";
const TOOL_NAME: &str = "statusline";
const FEATURE_KEY: &str = "tui_extensions_statusline";

/// What `codex-setup` did, for the summary it prints.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Report {
    pub(crate) config_path: PathBuf,
    /// Settings added, as `table.key` strings.
    pub(crate) added: Vec<String>,
    /// Settings left alone because they already had the right value, with a note.
    pub(crate) kept: Vec<String>,
    /// Settings left alone that keep cship from working as set up, with the fix.
    pub(crate) warnings: Vec<String>,
    /// Backup of the original file, when one was written.
    pub(crate) backup: Option<PathBuf>,
}

/// Run the subcommand: merge the settings and print what changed. Returns the
/// process exit code (`0` on success, `1` when the file could not be updated).
pub fn run(codex_home: Option<&Path>) -> i32 {
    let Some(dir) = codex_home
        .map(Path::to_path_buf)
        .or_else(default_codex_home)
    else {
        println!(
            "cship codex-setup: cannot locate the Codex home directory; pass --codex-home or set CODEX_HOME."
        );
        return 1;
    };
    match setup(&dir, crate::clock::now_epoch()) {
        Ok(report) => {
            print_report(&report);
            0
        }
        Err(e) => {
            println!("cship codex-setup: {e}");
            println!("Add the settings by hand instead: https://cship.dev/codex");
            1
        }
    }
}

/// `$CODEX_HOME`, else `~/.codex`, matching Codex's own lookup.
pub(crate) fn default_codex_home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| crate::platform::home_dir().map(|h| h.join(".codex")))
}

fn print_report(report: &Report) {
    let path = tilde(&report.config_path);
    if report.added.is_empty() {
        println!("· Codex: already set up in {path}, nothing changed");
    } else {
        println!("✓ Codex: updated {path}");
        for key in &report.added {
            println!("  + {key}");
        }
        for note in &report.kept {
            println!("  = {note}");
        }
        if let Some(backup) = &report.backup {
            println!("  · Backup: {}", tilde(backup));
        }
        println!("  · Restart Codex to load the cship status line");
    }
    for warning in &report.warnings {
        println!("! Codex: {warning}");
    }
}

/// `path` with the home directory shortened to `~`, for display.
fn tilde(path: &Path) -> String {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    match home.and_then(|h| path.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => path.display().to_string(),
    }
}

/// Whether an `mcp_servers.cship` command runs this cship: the bare name
/// (resolved on PATH) or this binary's own path.
fn runs_this_cship(command: &str) -> bool {
    command == SERVER_NAME || std::env::current_exe().is_ok_and(|exe| exe == Path::new(command))
}

/// Whether `program` names a cship binary: the bare name `cship`, or any path
/// whose last component is `cship` or `cship.exe`. Both `/` and `\` count as
/// separators, so a Windows path is recognized on every platform. Unlike
/// [`runs_this_cship`], this accepts any install location, which is what
/// `cship uninstall` needs to tell its own entries from another tool's.
pub(crate) fn is_cship_program(program: &str) -> bool {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    name.eq_ignore_ascii_case("cship") || name.eq_ignore_ascii_case("cship.exe")
}

/// Whether a shell command line, such as a `statusLine` command, runs cship:
/// its first word (or a leading quoted path) passes [`is_cship_program`].
/// Arguments after it, such as `--config <file>`, are ignored.
pub(crate) fn command_line_runs_cship(command: &str) -> bool {
    command_line_program(command).is_some_and(is_cship_program)
}

/// The program a shell command line runs: its first word, or a leading quoted
/// path without the quotes. `None` when an opening quote is never closed.
pub(crate) fn command_line_program(command: &str) -> Option<&str> {
    let command = command.trim_start();
    match command.chars().next() {
        Some(quote @ ('"' | '\'')) => {
            let rest = &command[1..];
            rest.find(quote).map(|end| &rest[..end])
        }
        _ => Some(command.split_whitespace().next().unwrap_or("")),
    }
}

/// Write `doc` to `<codex_home>/config.toml` with [`replace_file`], backing up
/// `original` (the file's old text, when there was a file) first. Returns the
/// backup path, when one was written.
pub(crate) fn write_config(
    codex_home: &Path,
    original: Option<&str>,
    doc: &DocumentMut,
    now: u64,
) -> Result<Option<PathBuf>, String> {
    std::fs::create_dir_all(codex_home)
        .map_err(|e| format!("cannot create {}: {e}", codex_home.display()))?;
    replace_file(
        &codex_home.join("config.toml"),
        original,
        &doc.to_string(),
        now,
    )
}

/// Replace the file at `path` with `contents` without ever leaving it
/// half-written. When `original` (the file's old text) is given, it is first
/// saved next to `path` as `<name>.cship-backup-<now>` (with `-1`, `-2`, ...
/// added if that name is taken). The new text goes to a temp file beside the
/// real file, which is then renamed over it. A symlinked `path` is followed,
/// so the link keeps pointing at the updated file, and the old file's
/// permissions carry over to both the backup and the new file. Returns the
/// backup path, when one was written.
pub(crate) fn replace_file(
    path: &Path,
    original: Option<&str>,
    contents: &str,
    now: u64,
) -> Result<Option<PathBuf>, String> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let permissions = std::fs::metadata(&target).ok().map(|m| m.permissions());
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut backup = None;
    if let Some(text) = original {
        let backup_path = write_new_backup(path, &name, text, now)?;
        if let Some(perms) = &permissions {
            let _ = std::fs::set_permissions(&backup_path, perms.clone());
        }
        backup = Some(backup_path);
    }

    let target_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or(name);
    let tmp = target.with_file_name(format!("{target_name}.cship-tmp"));
    let written = std::fs::write(&tmp, contents).and_then(|()| match &permissions {
        Some(perms) => std::fs::set_permissions(&tmp, perms.clone()),
        None => Ok(()),
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("cannot write {}: {e}", tmp.display()));
    }
    std::fs::rename(&tmp, &target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot replace {}: {e}", target.display())
    })?;
    Ok(backup)
}

/// Write `text` to a backup file next to `path` that does not exist yet, so an
/// earlier backup from the same second is never overwritten.
fn write_new_backup(path: &Path, name: &str, text: &str, now: u64) -> Result<PathBuf, String> {
    use std::io::Write;
    for n in 0..100u32 {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!("-{n}")
        };
        let candidate = path.with_file_name(format!("{name}.cship-backup-{now}{suffix}"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut file) => {
                return file
                    .write_all(text.as_bytes())
                    .map(|()| candidate.clone())
                    .map_err(|e| format!("cannot write backup {}: {e}", candidate.display()));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("cannot write backup {}: {e}", candidate.display())),
        }
    }
    Err(format!(
        "cannot pick a free backup name next to {}",
        path.display()
    ))
}

/// Merge the settings into `<codex_home>/config.toml`. `now` names the backup.
pub(crate) fn setup(codex_home: &Path, now: u64) -> Result<Report, String> {
    let config_path = codex_home.join("config.toml");
    let original = match std::fs::read_to_string(&config_path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("cannot read {}: {e}", config_path.display())),
    };

    let mut doc: DocumentMut = original.as_deref().unwrap_or("").parse().map_err(|e| {
        format!(
            "{} is not valid TOML, so it was left unchanged: {e}",
            config_path.display()
        )
    })?;

    let mut report = Report {
        config_path: config_path.clone(),
        ..Default::default()
    };
    merge(&mut doc, &mut report)?;

    if report.added.is_empty() {
        return Ok(report);
    }

    report.backup = write_config(codex_home, original.as_deref(), &doc, now)?;
    Ok(report)
}

/// Add each missing setting to `doc`, recording what happened in `report`.
fn merge(doc: &mut DocumentMut, report: &mut Report) -> Result<(), String> {
    // [mcp_servers.cship]
    let servers = table_like_mut(doc.as_table_mut(), "mcp_servers")?;
    if let Some(existing) = servers.get(SERVER_NAME) {
        let command = existing
            .as_table_like()
            .and_then(|t| t.get("command"))
            .and_then(Item::as_str);
        match command {
            Some(cmd) if runs_this_cship(cmd) => report
                .kept
                .push(format!("mcp_servers.{SERVER_NAME} (already defined)")),
            _ => report.warnings.push(format!(
                "mcp_servers.{SERVER_NAME} runs {:?}, not the installed cship; set command = \"cship\" under [mcp_servers.{SERVER_NAME}] to use it",
                command.unwrap_or("(no command)")
            )),
        }
    } else {
        let mut server = Table::new();
        server.insert("command", value("cship"));
        let mut args = toml_edit::Array::new();
        args.push("codex-mcp");
        server.insert("args", value(args));
        servers.insert(SERVER_NAME, Item::Table(server));
        report.added.push(format!("mcp_servers.{SERVER_NAME}"));
    }

    // [features] tui_extensions_statusline = true
    let features = table_like_mut(doc.as_table_mut(), "features")?;
    match features.get(FEATURE_KEY).and_then(Item::as_bool) {
        None if !features.contains_key(FEATURE_KEY) => {
            features.insert(FEATURE_KEY, value(true));
            report.added.push(format!("features.{FEATURE_KEY}"));
        }
        Some(true) => report.kept.push(format!("features.{FEATURE_KEY} (already true)")),
        _ => report.warnings.push(format!(
            "features.{FEATURE_KEY} is set but not true, which turns custom status lines off on every Codex release; set it to true"
        )),
    }

    // [tui] status_line_provider = { server = "cship", tool = "statusline" }
    let tui = table_like_mut(doc.as_table_mut(), "tui")?;
    if let Some(existing) = tui.get("status_line_provider") {
        let ours = existing
            .as_table_like()
            .and_then(|t| t.get("server"))
            .and_then(Item::as_str)
            == Some(SERVER_NAME);
        if ours {
            report
                .kept
                .push("tui.status_line_provider (already cship)".to_string());
        } else {
            report.warnings.push(
                "tui.status_line_provider selects another provider; pick cship in Codex's /statusline to switch".to_string(),
            );
        }
    } else {
        let mut provider = InlineTable::new();
        provider.insert("server", SERVER_NAME.into());
        provider.insert("tool", TOOL_NAME.into());
        tui.insert("status_line_provider", value(provider));
        report.added.push("tui.status_line_provider".to_string());
    }
    Ok(())
}

/// Get `key` under `parent` as an editable table, creating an implicit table
/// (so no empty `[key]` header is written) when it is missing. A key holding a
/// non-table value is an error: the user's value is never replaced.
fn table_like_mut<'a>(parent: &'a mut Table, key: &str) -> Result<&'a mut dyn TableLike, String> {
    if !parent.contains_key(key) {
        let mut table = Table::new();
        table.set_implicit(true);
        parent.insert(key, Item::Table(table));
    }
    parent
        .get_mut(key)
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| format!("`{key}` in config.toml is not a table, so it was left unchanged"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_on(original: Option<&str>) -> (Report, String, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        if let Some(text) = original {
            std::fs::write(dir.path().join("config.toml"), text).unwrap();
        }
        let report = setup(dir.path(), 1_700_000_000).unwrap();
        let out = std::fs::read_to_string(dir.path().join("config.toml")).unwrap_or_default();
        (report, out, dir)
    }

    fn parsed(text: &str) -> toml::Table {
        toml::from_str(text).expect("result must be valid TOML")
    }

    #[test]
    fn test_creates_config_when_missing() {
        let (report, out, dir) = run_on(None);
        let t = parsed(&out);
        assert_eq!(t["mcp_servers"]["cship"]["command"].as_str(), Some("cship"));
        assert_eq!(
            t["mcp_servers"]["cship"]["args"].as_array().unwrap()[0].as_str(),
            Some("codex-mcp")
        );
        assert_eq!(
            t["features"]["tui_extensions_statusline"].as_bool(),
            Some(true)
        );
        assert_eq!(
            t["tui"]["status_line_provider"]["server"].as_str(),
            Some("cship")
        );
        assert_eq!(
            t["tui"]["status_line_provider"]["tool"].as_str(),
            Some("statusline")
        );
        assert_eq!(report.added.len(), 3);
        assert!(report.backup.is_none(), "nothing to back up");
        assert!(!dir.path().join("config.toml.cship-tmp").exists());
    }

    #[test]
    fn test_extends_existing_tables_without_duplicate_headers() {
        let original = "# my codex config\nmodel = \"gpt-5.5\"\n\n[features]\nweb_search = true\n\n[tui]\nanimations = false # keep me\n\n[mcp_servers.other]\ncommand = \"other\"\n";
        let (_, out, _) = run_on(Some(original));
        assert_eq!(out.matches("[features]").count(), 1, "{out}");
        assert_eq!(out.matches("[tui]").count(), 1, "{out}");
        assert!(out.contains("# my codex config"), "comments kept: {out}");
        assert!(out.contains("animations = false # keep me"), "{out}");
        let t = parsed(&out);
        assert_eq!(t["features"]["web_search"].as_bool(), Some(true));
        assert_eq!(
            t["features"]["tui_extensions_statusline"].as_bool(),
            Some(true)
        );
        assert_eq!(t["mcp_servers"]["other"]["command"].as_str(), Some("other"));
        assert_eq!(t["mcp_servers"]["cship"]["command"].as_str(), Some("cship"));
        assert_eq!(t["model"].as_str(), Some("gpt-5.5"));
    }

    #[test]
    fn test_never_overwrites_existing_values() {
        let original = "[features]\ntui_extensions_statusline = false\n\n[tui]\nstatus_line_provider = { server = \"work\", tool = \"usage\" }\n\n[mcp_servers.cship]\ncommand = \"/opt/cship\"\nargs = [\"--config\", \"/x.toml\", \"codex-mcp\"]\n";
        let (report, out, dir) = run_on(Some(original));
        assert!(report.added.is_empty());
        assert_eq!(out, original, "file untouched");
        assert!(report.backup.is_none(), "no backup when nothing changes");
        assert!(report.kept.is_empty());
        assert_eq!(report.warnings.len(), 3);
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("another provider"))
        );
        let feature = report
            .warnings
            .iter()
            .find(|w| w.contains("not true"))
            .expect("feature warning");
        assert!(feature.contains("set it to true"), "{feature}");
        assert!(
            !feature.contains("/experimental"),
            "Codex 0.178.0+ has no /experimental toggle: {feature}"
        );
        assert!(
            report.warnings.iter().any(|w| w.contains("\"/opt/cship\"")),
            "a cship server running another binary is reported: {:?}",
            report.warnings
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn test_is_idempotent() {
        let (_, first, dir) = run_on(Some("model = \"x\"\n"));
        let report = setup(dir.path(), 1_700_000_001).unwrap();
        assert!(report.added.is_empty());
        let second = std::fs::read_to_string(dir.path().join("config.toml")).unwrap();
        assert_eq!(first, second);
        assert!(report.kept.iter().any(|k| k.contains("already cship")));
        assert!(
            report.warnings.is_empty(),
            "own entries raise no warnings: {:?}",
            report.warnings
        );
    }

    #[test]
    fn test_own_binary_path_is_not_a_stale_command() {
        let exe = std::env::current_exe().unwrap();
        let original = format!(
            "[mcp_servers.cship]\ncommand = {:?}\nargs = [\"codex-mcp\"]\n",
            exe.display().to_string()
        );
        let (report, _, _) = run_on(Some(&original));
        assert!(
            report.kept.iter().any(|k| k.contains("mcp_servers.cship")),
            "{report:?}"
        );
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    }

    #[test]
    fn test_backs_up_original_before_changing() {
        let original = "model = \"x\"\n";
        let (report, _, dir) = run_on(Some(original));
        let backup = report.backup.unwrap();
        assert_eq!(
            backup,
            dir.path().join("config.toml.cship-backup-1700000000")
        );
        assert_eq!(std::fs::read_to_string(backup).unwrap(), original);
    }

    #[test]
    fn test_handles_inline_and_dotted_tables() {
        let original = "features = { web_search = true }\ntui.animations = false\n";
        let (_, out, _) = run_on(Some(original));
        let t = parsed(&out);
        assert_eq!(t["features"]["web_search"].as_bool(), Some(true));
        assert_eq!(
            t["features"]["tui_extensions_statusline"].as_bool(),
            Some(true)
        );
        assert_eq!(t["tui"]["animations"].as_bool(), Some(false));
        assert_eq!(
            t["tui"]["status_line_provider"]["server"].as_str(),
            Some("cship")
        );
    }

    #[test]
    fn test_invalid_toml_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "[features\nbroken").unwrap();
        let err = setup(dir.path(), 0).unwrap_err();
        assert!(err.contains("not valid TOML"), "{err}");
        assert_eq!(std::fs::read_to_string(path).unwrap(), "[features\nbroken");
    }

    #[test]
    fn test_non_table_key_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "tui = \"compact\"\n").unwrap();
        let err = setup(dir.path(), 0).unwrap_err();
        assert!(err.contains("`tui`"), "{err}");
        assert_eq!(
            std::fs::read_to_string(path).unwrap(),
            "tui = \"compact\"\n"
        );
    }

    #[test]
    fn test_creates_codex_home_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("nested").join(".codex");
        let report = setup(&home, 0).unwrap();
        assert_eq!(report.added.len(), 3);
        assert!(home.join("config.toml").exists());
    }

    #[test]
    fn test_replace_file_backs_up_and_never_overwrites_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "one").unwrap();
        let first = replace_file(&path, Some("one"), "two", 7).unwrap().unwrap();
        let second = replace_file(&path, Some("two"), "three", 7)
            .unwrap()
            .unwrap();
        assert_eq!(first, dir.path().join("settings.json.cship-backup-7"));
        assert_eq!(second, dir.path().join("settings.json.cship-backup-7-1"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "two");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "three");
        assert!(!dir.path().join("settings.json.cship-tmp").exists());
    }

    #[cfg(unix)]
    #[test]
    fn test_replace_file_follows_symlink_and_keeps_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let real_dir = dir.path().join("dotfiles");
        std::fs::create_dir(&real_dir).unwrap();
        let real = real_dir.join("config.toml");
        std::fs::write(&real, "old").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.path().join("config.toml");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let backup = replace_file(&link, Some("old"), "new", 9).unwrap().unwrap();

        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink(),
            "the link stays a link"
        );
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&real), 0o600);
        assert_eq!(mode(&backup), 0o600);
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), "old");
    }
}
