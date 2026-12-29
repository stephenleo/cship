//! `cship doctor`: checks that cship is set up correctly and says what to fix.
//!
//! It checks, in order:
//!
//! - **Hosts.** Whether Claude Code, Codex CLI and Antigravity CLI run cship as
//!   their status line, using the same paths and the same "runs cship" test as
//!   `cship uninstall`. For Claude Code that covers every settings file it
//!   takes `statusLine` from, not only the user's.
//! - **Binary.** Whether the command each wired host runs resolves to an
//!   executable, and whether that is this binary.
//! - **Config.** Which config file is used (the same discovery as
//!   `cship explain`, starting from the current directory), whether it parses,
//!   and every key the config schema does not know, with the closest known key
//!   as a suggestion. The config structs keep accepting unknown fields; the
//!   check walks the parsed TOML against [`crate::config::schema_json`].
//! - **Credentials.** Whether an OAuth token can be found when the layout uses
//!   `$cship.usage_limits` or `$cship.account`. The token is never printed.
//!
//! Each line is `ok`, `warn` or `fail`, with a one-line fix for the last two.
//! The exit code is 1 when any line fails. Nothing is written to disk.

use std::path::{Path, PathBuf};

use serde_json::Value as Json;

use crate::codex::setup::{SERVER_NAME, command_line_program, is_cship_program};
use crate::config::ConfigSource;

/// Keys serde accepts through `#[serde(alias)]`, which the schema does not
/// list: `(schema definition, alias, field it stands for)`.
const SCHEMA_ALIASES: &[(&str, &str, &str)] = &[
    ("CostConfig", "total_duration", "total_duration_ms"),
    ("CostConfig", "total_api_duration", "total_api_duration_ms"),
];

/// How long `<binary> --version` may take before it counts as not answering.
const VERSION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Ok,
    Warn,
    Fail,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Warn => "warn",
            Status::Fail => "fail",
        }
    }
}

/// One report line, with the fix shown under it.
#[derive(Debug)]
struct Check {
    status: Status,
    message: String,
    fix: Option<String>,
}

impl Check {
    fn ok(message: impl Into<String>) -> Self {
        Check {
            status: Status::Ok,
            message: message.into(),
            fix: None,
        }
    }
    fn warn(message: impl Into<String>, fix: impl Into<String>) -> Self {
        Check {
            status: Status::Warn,
            message: message.into(),
            fix: Some(fix.into()),
        }
    }
    fn fail(message: impl Into<String>, fix: impl Into<String>) -> Self {
        Check {
            status: Status::Fail,
            message: message.into(),
            fix: Some(fix.into()),
        }
    }
}

/// Run the checks, print the report and return the exit code: `0` when no
/// check failed, `1` otherwise.
pub fn run(config_override: Option<&Path>) -> i32 {
    let cwd = std::env::current_dir().ok();
    let mut sections: Vec<(&str, Vec<Check>)> = Vec::new();

    let mut hosts = Vec::new();
    match crate::platform::home_dir() {
        Some(home) => hosts.extend(check_hosts(&home, cwd.as_deref())),
        None => hosts.push(Check::fail(
            "cannot determine the home directory",
            "set HOME (or USERPROFILE on Windows), or CLAUDE_HOME to the parent of .claude",
        )),
    }
    sections.push(("Hosts", hosts));

    let (config_checks, cfg) = check_config(config_override, cwd.as_deref().and_then(Path::to_str));
    sections.push(("Config", config_checks));

    sections.push(("Credentials", check_credentials(cfg.as_ref())));

    println!("cship doctor (cship {})", env!("CARGO_PKG_VERSION"));
    let (mut failed, mut warned) = (0, 0);
    for (title, checks) in &sections {
        println!();
        println!("{title}");
        for check in checks {
            match check.status {
                Status::Fail => failed += 1,
                Status::Warn => warned += 1,
                Status::Ok => {}
            }
            println!("  {:<4}  {}", check.status.label(), check.message);
            if let Some(fix) = &check.fix {
                println!("        fix: {fix}");
            }
        }
    }
    println!();
    println!(
        "{failed} failed, {warned} {}.",
        if warned == 1 { "warning" } else { "warnings" }
    );
    if failed > 0 { 1 } else { 0 }
}

// ── Hosts ──────────────────────────────────────────────────────────────────

/// What a host's settings say about its status line.
#[derive(Debug, PartialEq)]
enum Wiring {
    /// Runs cship; holds the program to resolve.
    Cship(String),
    /// Runs something else; holds a description of it.
    Other(String),
    NotSet,
    FileMissing,
    /// The file exists but cannot be read or parsed.
    Broken(String),
}

const STATUS_LINE_FIX: &str =
    r#"set "statusLine": {"type": "command", "command": "cship"} in this file"#;

const BROKEN_FILE_FIX: &str = "fix the file so it parses, then run `cship doctor` again";

fn check_hosts(home: &Path, cwd: Option<&Path>) -> Vec<Check> {
    let agy = crate::uninstall::antigravity_settings_path(home);
    let codex = crate::uninstall::codex_home(home).join("config.toml");

    let claude = check_claude_code(&claude_settings_files(home, cwd));
    let (mut checks, mut wired_any) = (claude.checks, claude.wired);
    let hosts = [
        ("Codex CLI", read_codex_status_line(&codex), codex),
        ("Antigravity CLI", read_json_status_line(&agy), agy),
    ];
    for (name, (wiring, extra), path) in hosts {
        let shown = path.display();
        let fix = if name == "Codex CLI" {
            "run `cship codex-setup`"
        } else {
            STATUS_LINE_FIX
        };
        match wiring {
            Wiring::Cship(program) => {
                wired_any = true;
                checks.push(Check::ok(format!("{name}: runs cship ({shown})")));
                checks.push(check_binary(name, &program));
            }
            Wiring::Other(what) => checks.push(Check::warn(
                format!("{name}: status line runs {what}, not cship ({shown})"),
                fix,
            )),
            Wiring::NotSet => checks.push(Check::warn(
                format!("{name}: no cship status line set in {shown}"),
                fix,
            )),
            Wiring::FileMissing => {
                checks.push(Check::ok(format!("{name}: {shown} not found, skipped")))
            }
            Wiring::Broken(e) => checks.push(Check::fail(
                format!("{name}: cannot read {shown}: {e}"),
                BROKEN_FILE_FIX,
            )),
        }
        checks.extend(extra);
    }
    if !wired_any {
        // When another Claude Code settings file overrides a cship entry, the
        // installer would only rewrite the entry that is already there, so
        // point at the warning that names the file to change instead.
        let fix = if claude.overridden {
            "see the Claude Code warning above: a higher-priority settings file runs another command"
        } else {
            "run the installer, `cship codex-setup` for Codex CLI, or set statusLine by hand (https://cship.dev)"
        };
        checks.push(Check::fail("no host runs cship as its status line", fix));
    }
    checks
}

// ── Claude Code settings ───────────────────────────────────────────────────

/// Who a Claude Code settings file belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// Set by an administrator; the user cannot change it.
    Managed,
    /// `.claude/settings.local.json` or `.claude/settings.json` of a project.
    Project,
    User,
}

/// Where an administrator puts Claude Code's managed settings.
const MANAGED_SETTINGS: &str = if cfg!(target_os = "macos") {
    "/Library/Application Support/ClaudeCode/managed-settings.json"
} else if cfg!(windows) {
    r"C:\Program Files\ClaudeCode\managed-settings.json"
} else {
    "/etc/claude-code/managed-settings.json"
};

/// [`MANAGED_SETTINGS`], or `CSHIP_MANAGED_SETTINGS` when set. The override
/// lets tests run the binary without reading the machine's real managed
/// settings, which an administrator may have set.
fn managed_settings_path() -> PathBuf {
    match std::env::var_os("CSHIP_MANAGED_SETTINGS") {
        Some(path) if !path.is_empty() => PathBuf::from(path),
        _ => PathBuf::from(MANAGED_SETTINGS),
    }
}

const MANAGED_FIX: &str =
    "a user cannot change managed settings; ask your administrator about this file";

/// The settings files Claude Code takes `statusLine` from, highest priority
/// first: managed, the project's local and shared files, then the user's.
fn claude_settings_files(home: &Path, cwd: Option<&Path>) -> Vec<(Scope, PathBuf)> {
    let user = crate::platform::claude_config_dir_in(home).join("settings.json");
    let mut files = vec![(Scope::Managed, managed_settings_path())];
    if let Some(project) = cwd.and_then(|cwd| project_claude_dir(home, cwd)) {
        for name in ["settings.local.json", "settings.json"] {
            let path = project.join(name);
            // `CLAUDE_CONFIG_DIR` can point at the project's own `.claude`.
            if !same_file(&path, &user) {
                files.push((Scope::Project, path));
            }
        }
    }
    files.push((Scope::User, user));
    files
}

/// The first `.claude` directory from `cwd` upwards. The walk stops before
/// `home`, whose `.claude` holds user settings rather than a project's.
fn project_claude_dir(home: &Path, cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors()
        .take_while(|dir| !same_file(dir, home))
        .map(|dir| dir.join(".claude"))
        .find(|dir| dir.is_dir())
}

/// Whether both paths exist and name the same file or directory.
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Report every settings file that sets `statusLine` and which one Claude Code
/// uses. `files` is in priority order. Also returns whether that one runs cship.
/// What [`check_claude_code`] found.
struct ClaudeCode {
    checks: Vec<Check>,
    /// The settings file Claude Code uses runs cship.
    wired: bool,
    /// A higher-priority file runs another command over a cship entry, which
    /// the checks already report with the file to change.
    overridden: bool,
}

fn check_claude_code(files: &[(Scope, PathBuf)]) -> ClaudeCode {
    let mut checks = Vec::new();
    // The files that set `statusLine`, highest priority first.
    let mut set = Vec::new();
    let mut user_without = None;
    for (scope, path) in files {
        match read_json_status_line(path).0 {
            wiring @ (Wiring::Cship(_) | Wiring::Other(_)) => set.push((*scope, path, wiring)),
            Wiring::Broken(e) => {
                let message = format!("Claude Code: cannot read {}: {e}", path.display());
                checks.push(if *scope == Scope::Managed {
                    Check::warn(message, MANAGED_FIX)
                } else {
                    Check::fail(message, BROKEN_FILE_FIX)
                });
            }
            missing @ (Wiring::NotSet | Wiring::FileMissing) => {
                if *scope == Scope::User {
                    user_without = Some((missing, path));
                }
            }
        }
    }

    let Some((scope, path, wiring)) = set.first() else {
        match user_without {
            Some((Wiring::NotSet, path)) => checks.push(Check::warn(
                format!(
                    "Claude Code: no cship status line set in {}",
                    path.display()
                ),
                STATUS_LINE_FIX,
            )),
            Some((_, path)) => checks.push(Check::ok(format!(
                "Claude Code: {} not found, skipped",
                path.display()
            ))),
            None => {}
        }
        return ClaudeCode {
            checks,
            wired: false,
            overridden: false,
        };
    };
    let shown = path.display();
    let used = if set.len() > 1 {
        ", Claude Code uses this one"
    } else {
        ""
    };
    let mut wired = false;
    let mut overridden_cship = false;
    match wiring {
        Wiring::Cship(program) => {
            wired = true;
            checks.push(Check::ok(format!(
                "Claude Code: runs cship ({shown}){used}"
            )));
            checks.push(check_binary("Claude Code", program));
        }
        Wiring::Other(what) => {
            let overridden = set
                .iter()
                .find(|(_, _, wiring)| matches!(wiring, Wiring::Cship(_)));
            let mut message =
                format!("Claude Code: status line runs {what}, not cship ({shown}){used}");
            overridden_cship = overridden.is_some();
            if let Some((_, cship, _)) = overridden {
                message += &format!(", and overrides the cship entry in {}", cship.display());
            }
            let fix = if *scope == Scope::Managed {
                MANAGED_FIX
            } else if overridden.is_some() {
                "remove statusLine from the file Claude Code uses, or set it to run cship there"
            } else {
                STATUS_LINE_FIX
            };
            checks.push(Check::warn(message, fix));
        }
        _ => {}
    }
    for (_, path, wiring) in &set[1..] {
        let what = match wiring {
            Wiring::Other(what) => what,
            _ => "cship",
        };
        checks.push(Check::ok(format!(
            "Claude Code: status line runs {what} ({}), not used, a higher-priority file sets one",
            path.display()
        )));
    }
    ClaudeCode {
        checks,
        wired,
        overridden: overridden_cship,
    }
}

/// The `statusLine` of a Claude Code or Antigravity CLI `settings.json`.
fn read_json_status_line(path: &Path) -> (Wiring, Vec<Check>) {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Wiring::FileMissing, vec![]),
        Err(e) => return (Wiring::Broken(e.to_string()), vec![]),
    };
    let json: Json = match serde_json::from_str(&raw) {
        Ok(json) => json,
        Err(e) => return (Wiring::Broken(e.to_string()), vec![]),
    };
    (json_status_line(&json), vec![])
}

fn json_status_line(json: &Json) -> Wiring {
    let Some(status_line) = json.get("statusLine") else {
        return Wiring::NotSet;
    };
    let Some(command) = status_line.get("command").and_then(Json::as_str) else {
        return Wiring::Other("no command".into());
    };
    let kind = status_line.get("type").and_then(Json::as_str);
    match command_line_program(command) {
        Some(program) if is_cship_program(program) => {
            if kind == Some("command") {
                Wiring::Cship(program.to_string())
            } else {
                Wiring::Other(format!(
                    "cship with \"type\": {}, which is not \"command\"",
                    kind.map_or_else(|| "missing".to_string(), |k| format!("{k:?}"))
                ))
            }
        }
        _ => Wiring::Other(format!("{command:?}")),
    }
}

/// The cship status line entries in Codex's `config.toml`: the
/// `tui.status_line_provider` that selects the `cship` MCP server, and that
/// server's command. Also returns a warning when the feature flag is off.
fn read_codex_status_line(path: &Path) -> (Wiring, Vec<Check>) {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Wiring::FileMissing, vec![]),
        Err(e) => return (Wiring::Broken(e.to_string()), vec![]),
    };
    let doc: toml::Table = match toml::from_str(&raw) {
        Ok(doc) => doc,
        Err(e) => return (Wiring::Broken(one_line(&e.to_string())), vec![]),
    };
    codex_status_line(&doc)
}

fn codex_status_line(doc: &toml::Table) -> (Wiring, Vec<Check>) {
    let mut extra = Vec::new();
    let feature = doc
        .get("features")
        .and_then(|f| f.get("tui_extensions_statusline"));
    if let Some(flag) = feature
        && flag.as_bool() != Some(true)
    {
        extra.push(Check::warn(
            "Codex CLI: features.tui_extensions_statusline is set but not true, which turns custom status lines off",
            "set tui_extensions_statusline = true under [features]",
        ));
    }
    let provider = doc
        .get("tui")
        .and_then(|t| t.get("status_line_provider"))
        .map(|p| p.get("server").and_then(toml::Value::as_str));
    let server_command = doc
        .get("mcp_servers")
        .and_then(|s| s.get(SERVER_NAME))
        .map(|s| s.get("command").and_then(toml::Value::as_str));
    let wiring = match (provider, server_command) {
        (None, _) => Wiring::NotSet,
        (Some(server), _) if server != Some(SERVER_NAME) => Wiring::Other(server.map_or_else(
            || "a provider with no server".to_string(),
            |s| format!("MCP server {s:?}"),
        )),
        (Some(_), None) => Wiring::Broken(format!(
            "tui.status_line_provider selects server \"{SERVER_NAME}\", but [mcp_servers.{SERVER_NAME}] is missing"
        )),
        (Some(_), Some(Some(cmd))) if is_cship_program(cmd) => Wiring::Cship(cmd.to_string()),
        (Some(_), Some(cmd)) => Wiring::Other(format!(
            "mcp_servers.{SERVER_NAME} with command {}",
            cmd.map_or_else(|| "(none)".to_string(), |c| format!("{c:?}"))
        )),
    };
    (wiring, extra)
}

// ── Binary ─────────────────────────────────────────────────────────────────

/// Whether `program`, as a host's settings name it, resolves to an executable
/// and whether that is this binary.
fn check_binary(host: &str, program: &str) -> Check {
    let ours = env!("CARGO_PKG_VERSION");
    let on_path = !program.contains(['/', '\\']);
    let Some(resolved) = resolve_program(program) else {
        return if on_path {
            Check::fail(
                format!("{host} binary: {program:?} is not on PATH"),
                "add the directory that holds cship to the PATH the host starts with, or use the binary's full path in the command",
            )
        } else {
            Check::fail(
                format!("{host} binary: {program} is not an executable file"),
                "point the command at the installed cship binary, or reinstall cship",
            )
        };
    };
    let binary = if on_path {
        format!("{program:?} on PATH ({})", resolved.display())
    } else {
        resolved.display().to_string()
    };
    let this = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.canonicalize().ok());
    if this.is_some() && resolved.canonicalize().ok() == this {
        return Check::ok(format!(
            "{host} binary: {binary}, this binary (cship {ours})"
        ));
    }
    match binary_version(&resolved) {
        Some(version) if version == ours => Check::ok(format!(
            "{host} binary: {binary} (cship {version}), another copy of this version"
        )),
        Some(version) => Check::warn(
            format!("{host} binary: {binary} is cship {version}, but this is cship {ours}"),
            "update or remove one copy so the host runs the version you expect",
        ),
        None => Check::warn(
            format!("{host} binary: {binary} did not print a cship version for `--version`"),
            "check that this file is the cship binary, or reinstall cship",
        ),
    }
}

/// Where a host finds `program`: a path (with `~` expanded) when it holds a
/// separator, else the first match on `PATH` (with `PATHEXT` on Windows).
fn resolve_program(program: &str) -> Option<PathBuf> {
    if program.is_empty() {
        return None;
    }
    if program.contains(['/', '\\']) {
        let path = expand_tilde(program);
        return is_executable(&path).then_some(path);
    }
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .flat_map(|dir| candidate_names(program).map(move |name| dir.join(name)))
        .find(|p| is_executable(p))
}

fn expand_tilde(program: &str) -> PathBuf {
    let home = std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE").filter(|h| !h.is_empty()));
    match (
        program.strip_prefix("~/").or(program.strip_prefix("~\\")),
        home,
    ) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(program),
    }
}

/// File names to look for on `PATH`: the name itself, and on Windows the name
/// with each `PATHEXT` extension when it has none.
fn candidate_names(program: &str) -> impl Iterator<Item = String> {
    let mut names = vec![program.to_string()];
    if cfg!(windows) && Path::new(program).extension().is_none() {
        let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT".to_string());
        names.extend(
            exts.split(';')
                .filter(|e| !e.is_empty())
                .map(|e| format!("{program}{}", e.to_ascii_lowercase())),
        );
    }
    names.into_iter()
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// The version `<binary> --version` prints as `cship <version>`, or `None`
/// when it fails, prints something else or takes longer than
/// [`VERSION_TIMEOUT`].
fn binary_version(binary: &Path) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut child = match Command::new(binary)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            tracing::debug!("cship doctor: cannot run {}: {e}", binary.display());
            return None;
        }
    };
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if start.elapsed() < VERSION_TIMEOUT => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    // Read on a helper thread: a wrapper that leaves a background process
    // holding the pipe open would otherwise block the read past the timeout.
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let _ = tx.send(stdout.read_to_string(&mut out).map(|_| out));
    });
    let remaining = VERSION_TIMEOUT.saturating_sub(start.elapsed());
    let out = match rx.recv_timeout(remaining) {
        Ok(Ok(out)) => out,
        _ => return None,
    };
    out.trim()
        .strip_prefix("cship ")
        .map(|v| v.trim().to_string())
}

// ── Config ─────────────────────────────────────────────────────────────────

/// Check the config file. Also returns the parsed config, when it parsed, for
/// the credentials check.
fn check_config(
    config_override: Option<&Path>,
    workspace_dir: Option<&str>,
) -> (Vec<Check>, Option<crate::config::CshipConfig>) {
    let source = crate::config::load_with_source(config_override, workspace_dir).source;
    let (path, dedicated) = match &source {
        ConfigSource::DedicatedFile(p) => (p.clone(), true),
        ConfigSource::ProjectLocal(p) | ConfigSource::Global(p) | ConfigSource::Override(p) => {
            (p.clone(), false)
        }
        ConfigSource::Default => {
            return (
                vec![Check::fail(
                    "no config file found, so the status line renders nothing",
                    "run `cship preset default -o ~/.config/cship.toml`",
                )],
                None,
            );
        }
    };
    let mut checks = vec![Check::ok(format!("using {source}"))];

    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(e) => {
            checks.push(Check::fail(
                format!("cannot read {}: {e}", path.display()),
                "check the path and the file's permissions",
            ));
            return (checks, None);
        }
    };
    let table: toml::Table = match toml::from_str(&raw) {
        Ok(table) => table,
        Err(e) => {
            checks.push(Check::fail(
                format!("not valid TOML: {}", one_line(&e.to_string())),
                "fix the syntax at the line shown",
            ));
            return (checks, None);
        }
    };

    let parsed = if dedicated {
        crate::config::parse_cship_toml(&raw)
    } else {
        crate::config::parse_starship_toml(&raw)
    };
    let cfg = match parsed {
        Ok(cfg) => {
            checks.push(Check::ok("parses"));
            Some(cfg)
        }
        Err(e) => {
            checks.push(Check::fail(
                format!(
                    "does not match the config schema: {}",
                    one_line(&e.to_string())
                ),
                "fix the value at the line shown (see https://cship.dev/configuration)",
            ));
            None
        }
    };

    let unknown = unknown_keys(&table, dedicated);
    if unknown.is_empty() {
        checks.push(Check::ok("no unknown keys"));
    }
    for key in unknown {
        let fix = match (&key.suggestion, key.top_level_module) {
            (_, true) => format!("move it under [cship] as cship.{}", key.name),
            (Some(s), false) => format!("did you mean `{s}`?"),
            (None, false) => {
                "remove it, or see https://cship.dev/configuration for the keys this table takes"
                    .to_string()
            }
        };
        checks.push(Check::warn(
            format!("unknown key {}, which cship ignores", key.path),
            fix,
        ));
    }

    if let Some(cfg) = &cfg {
        let has_format = cfg.format.as_deref().is_some_and(|f| !f.trim().is_empty());
        let rows = cfg.lines.as_ref().map_or(0, Vec::len);
        if has_format {
            checks.push(Check::ok("layout: `format` is set"));
        } else if rows > 0 {
            checks.push(Check::ok(format!(
                "layout: `lines` has {rows} row{}",
                if rows == 1 { "" } else { "s" }
            )));
        } else {
            checks.push(Check::fail(
                "no `lines` or `format` set under [cship], so the status line renders nothing",
                "add a layout such as lines = [\"$cship.model $cship.cost\"], or start from `cship preset default`",
            ));
        }
    }
    (checks, cfg)
}

/// The first and last lines of a multi-line parser error, joined, so the
/// report keeps one line per check.
fn one_line(message: &str) -> String {
    let lines: Vec<&str> = message
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    match lines.as_slice() {
        [] => String::new(),
        [only] => (*only).to_string(),
        [first, .., last] => format!("{first}: {last}"),
    }
}

/// A key the config schema does not know.
#[derive(Debug, PartialEq)]
struct UnknownKey {
    /// Dotted path as written in the file, e.g. `cship.context_bar.widht`.
    path: String,
    name: String,
    /// The closest known key in the same table, when one is close enough.
    suggestion: Option<String>,
    /// A module table written at the top level of a `cship.toml` that has a
    /// `[cship]` section, where it is ignored.
    top_level_module: bool,
}

/// Every key in the cship part of `table` that the config schema does not know.
/// `dedicated` is true for a `cship.toml`, which has either a `[cship]` section
/// or (the legacy form) the cship keys at the top level. A `starship.toml` has
/// only its `[cship]` section checked; its other sections belong to Starship.
fn unknown_keys(table: &toml::Table, dedicated: bool) -> Vec<UnknownKey> {
    let schema: Json = match serde_json::from_str(&crate::config::schema_json()) {
        Ok(schema) => schema,
        Err(e) => {
            tracing::warn!("cship doctor: cannot read the config schema: {e}");
            return vec![];
        }
    };
    let Some(cship_schema) = schema.pointer("/properties/cship") else {
        tracing::warn!("cship doctor: the config schema has no `cship` property");
        return vec![];
    };
    let mut out = Vec::new();
    match table.get("cship") {
        Some(section) => {
            walk(section, cship_schema, &schema, "cship", &mut out);
            if dedicated {
                let module_keys = schema_keys(cship_schema, &schema).0;
                for (key, _) in table {
                    if key == "cship" || key == "$schema" {
                        continue;
                    }
                    let top_level_module = module_keys.iter().any(|k| k == key);
                    out.push(UnknownKey {
                        path: key_path("", key),
                        name: key.clone(),
                        suggestion: if top_level_module {
                            None
                        } else {
                            closest(key, &["cship".to_string()])
                        },
                        top_level_module,
                    });
                }
            }
        }
        None if dedicated => {
            // Legacy wrapper-free cship.toml: the whole file is the cship table.
            let mut root = table.clone();
            root.remove("$schema");
            walk(
                &toml::Value::Table(root),
                cship_schema,
                &schema,
                "",
                &mut out,
            );
        }
        None => {}
    }
    out
}

/// Check `value` against `schema`, recording unknown keys under `path`.
fn walk(value: &toml::Value, schema: &Json, root: &Json, path: &str, out: &mut Vec<UnknownKey>) {
    match value {
        toml::Value::Table(table) => {
            let (known, map_values, is_struct) = schema_keys(schema, root);
            for (key, child) in table {
                let child_path = key_path(path, key);
                if let Some(child_schema) = property_schema(schema, root, key) {
                    walk(child, &child_schema, root, &child_path, out);
                } else if let Some(values) = &map_values {
                    walk(child, values, root, &child_path, out);
                } else if is_struct && !known.iter().any(|k| k == key) {
                    out.push(UnknownKey {
                        path: child_path,
                        name: key.clone(),
                        suggestion: closest(key, &known),
                        top_level_module: false,
                    });
                }
            }
        }
        toml::Value::Array(items) => {
            for alt in alternatives(schema, root) {
                if let Some(item_schema) = alt.get("items") {
                    for (i, item) in items.iter().enumerate() {
                        walk(item, item_schema, root, &format!("{path}[{i}]"), out);
                    }
                    break;
                }
            }
        }
        _ => {}
    }
}

/// `schema` with `$ref`s followed and `anyOf` / `oneOf` / `allOf` flattened
/// into the schemas that describe a table or an array.
fn alternatives<'a>(schema: &'a Json, root: &'a Json) -> Vec<&'a Json> {
    named_alternatives(schema, root, 0)
        .into_iter()
        .map(|(_, s)| s)
        .collect()
}

/// [`alternatives`], each paired with the name of the `$defs` entry it came
/// from, when it came through a `$ref`.
fn named_alternatives<'a>(
    schema: &'a Json,
    root: &'a Json,
    depth: usize,
) -> Vec<(Option<&'a str>, &'a Json)> {
    if depth > 16 {
        return vec![];
    }
    let mut out = Vec::new();
    if let Some(reference) = schema.get("$ref").and_then(Json::as_str) {
        let name = reference.rsplit('/').next();
        if let Some(target) = reference
            .strip_prefix('#')
            .and_then(|pointer| root.pointer(pointer))
        {
            for (inner, s) in named_alternatives(target, root, depth + 1) {
                out.push((inner.or(name), s));
            }
        }
    }
    for combinator in ["anyOf", "oneOf", "allOf"] {
        if let Some(list) = schema.get(combinator).and_then(Json::as_array) {
            for s in list {
                out.extend(named_alternatives(s, root, depth + 1));
            }
        }
    }
    if schema.get("properties").is_some()
        || schema.get("additionalProperties").is_some()
        || schema.get("items").is_some()
    {
        out.push((None, schema));
    }
    out
}

/// The keys a table schema knows (properties and serde aliases), the schema
/// for the values of a free-form map, and whether the schema is a struct that
/// lists its keys.
fn schema_keys(schema: &Json, root: &Json) -> (Vec<String>, Option<Json>, bool) {
    let mut known = Vec::new();
    let mut map_values = None;
    let mut is_struct = false;
    for (name, alt) in named_alternatives(schema, root, 0) {
        match alt.get("additionalProperties") {
            Some(Json::Bool(false)) | None => {}
            Some(Json::Bool(true)) => map_values = Some(Json::Object(Default::default())),
            Some(values) => map_values = Some(values.clone()),
        }
        if let Some(props) = alt.get("properties").and_then(Json::as_object) {
            is_struct = true;
            known.extend(props.keys().cloned());
            if let Some(name) = name {
                known.extend(
                    SCHEMA_ALIASES
                        .iter()
                        .filter(|(def, _, _)| *def == name)
                        .map(|(_, alias, _)| alias.to_string()),
                );
            }
        }
    }
    (known, map_values, is_struct)
}

/// The schema of property `key`, from the first alternative that lists it.
/// A serde alias gets the schema of the field it stands for.
fn property_schema(schema: &Json, root: &Json, key: &str) -> Option<Json> {
    for (name, alt) in named_alternatives(schema, root, 0) {
        let Some(props) = alt.get("properties").and_then(Json::as_object) else {
            continue;
        };
        if let Some(s) = props.get(key) {
            return Some(s.clone());
        }
        let field = SCHEMA_ALIASES
            .iter()
            .find(|(def, alias, _)| Some(*def) == name && *alias == key)
            .map(|(_, _, field)| *field);
        if let Some(s) = field.and_then(|f| props.get(f)) {
            return Some(s.clone());
        }
    }
    None
}

/// `parent.key`, with `key` quoted when it is not a bare TOML key.
fn key_path(parent: &str, key: &str) -> String {
    let bare = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    let key = if bare {
        key.to_string()
    } else {
        format!("{key:?}")
    };
    if parent.is_empty() {
        key
    } else {
        format!("{parent}.{key}")
    }
}

/// The known key closest to `key` by edit distance (with adjacent swaps
/// counting as one edit), when it is close enough to be a likely typo.
fn closest(key: &str, known: &[String]) -> Option<String> {
    let limit = (key.chars().count() / 3).max(2);
    known
        .iter()
        .map(|k| (edit_distance(key, k), k))
        .filter(|(d, _)| *d <= limit)
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| k.clone())
}

/// Optimal string alignment distance: insertions, deletions, substitutions
/// and swaps of two adjacent characters each cost one.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = best;
        }
    }
    d[a.len()][b.len()]
}

// ── Credentials ────────────────────────────────────────────────────────────

/// Whether the OAuth token that `$cship.usage_limits` and `$cship.account`
/// need can be found. Only runs the lookup when the layout uses one of them.
fn check_credentials(cfg: Option<&crate::config::CshipConfig>) -> Vec<Check> {
    let Some(cfg) = cfg else {
        return vec![Check::ok("skipped: the config did not load")];
    };
    let layout: String = cfg
        .format
        .iter()
        .chain(cfg.lines.iter().flatten())
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    let users: Vec<&str> = ["usage_limits", "account"]
        .into_iter()
        .filter(|m| layout.contains(&format!("$cship.{m}")))
        .collect();
    if users.is_empty() {
        return vec![Check::ok(
            "skipped: the layout uses neither $cship.usage_limits nor $cship.account",
        )];
    }
    let only_usage_limits = users == ["usage_limits"];
    if only_usage_limits && crate::modules::usage_limits::stdin_only(cfg.usage_limits.as_ref()) {
        return vec![Check::ok(
            "skipped: usage_limits has stdin_only = true, so no OAuth token is needed",
        )];
    }
    let needed_by = users
        .iter()
        .map(|m| format!("$cship.{m}"))
        .collect::<Vec<_>>()
        .join(" and ");
    // Reads the credential store like the render path does. The token is
    // dropped here and never printed.
    match crate::platform::get_oauth_token() {
        Ok(_) => vec![Check::ok(format!(
            "OAuth token found (needed by {needed_by})"
        ))],
        Err(e) => vec![Check::warn(
            format!("no usable OAuth token for {needed_by}: {e}"),
            "log in to Claude Code with a Claude subscription, then run `cship doctor` again",
        )],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> toml::Table {
        toml::from_str(text).unwrap()
    }

    fn paths(unknown: &[UnknownKey]) -> Vec<(&str, Option<&str>)> {
        unknown
            .iter()
            .map(|k| (k.path.as_str(), k.suggestion.as_deref()))
            .collect()
    }

    #[test]
    fn test_schema_aliases_match_config_aliases() {
        let ours: Vec<(&str, &str)> = SCHEMA_ALIASES
            .iter()
            .map(|(_, alias, field)| (*alias, *field))
            .collect();
        assert_eq!(
            ours,
            crate::docs_examples::SERDE_ALIASES,
            "update SCHEMA_ALIASES to match src/config.rs"
        );
    }

    #[cfg(unix)]
    #[test]
    fn test_binary_version_times_out_when_a_child_keeps_stdout_open() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("cship");
        std::fs::write(&script, "#!/bin/sh\n(sleep 30 &)\necho \"cship 2.0.0\"\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let start = std::time::Instant::now();
        let _ = binary_version(&script);

        assert!(
            start.elapsed() < VERSION_TIMEOUT + std::time::Duration::from_secs(2),
            "took {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn test_edit_distance_counts_swaps_as_one() {
        assert_eq!(edit_distance("widht", "width"), 1);
        assert_eq!(edit_distance("style", "style"), 0);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
    }

    #[test]
    fn test_closest_skips_far_keys() {
        let known = vec!["width".to_string(), "style".to_string()];
        assert_eq!(closest("widht", &known).as_deref(), Some("width"));
        assert_eq!(closest("colour_scheme", &known), None);
    }

    #[test]
    fn test_unknown_key_in_module_table_gets_suggestion() {
        let t = parse(
            "[cship]\nlines = [\"$cship.context_bar\"]\n[cship.context_bar]\nwidht = 20\nwidth = 5\n",
        );
        let unknown = unknown_keys(&t, false);
        assert_eq!(
            paths(&unknown),
            vec![("cship.context_bar.widht", Some("width"))]
        );
    }

    #[test]
    fn test_known_config_has_no_unknown_keys() {
        let t = parse(
            r#"
"$schema" = "https://cship.dev/config-schema.json"
[cship]
lines = ["$cship.model"]
[cship.model]
style = "bold"
[cship.cost.total_duration]
format = "{value}"
[cship.cost.total_api_duration_ms]
format = "{value}"
[cship.account.labels]
"Any Org Name" = "work"
[cship.usage_limits]
stdin_only = true
"#,
        );
        assert_eq!(paths(&unknown_keys(&t, true)), vec![]);
    }

    #[test]
    fn test_unknown_keys_at_every_depth() {
        let t = parse(
            "[cship]\nlinez = []\n[cship.modle]\nstyle = \"x\"\n[cship.cost.total_cost_usd]\nformatt = \"x\"\n",
        );
        assert_eq!(
            paths(&unknown_keys(&t, false)),
            vec![
                ("cship.cost.total_cost_usd.formatt", Some("format")),
                ("cship.linez", Some("lines")),
                ("cship.modle", Some("model")),
            ]
        );
    }

    #[test]
    fn test_starship_sections_are_not_checked() {
        let t = parse("[git_branch]\nwhatever = 1\n[cship]\nlines = []\n");
        assert!(unknown_keys(&t, false).is_empty());
    }

    #[test]
    fn test_legacy_cship_toml_is_checked_from_the_root() {
        let t = parse("lines = []\n[context_bar]\nwidht = 3\n");
        assert_eq!(
            paths(&unknown_keys(&t, true)),
            vec![("context_bar.widht", Some("width"))]
        );
    }

    #[test]
    fn test_top_level_module_beside_cship_section_is_flagged() {
        let t = parse("[cship]\nlines = []\n[model]\nstyle = \"x\"\n[chsip.cost]\n");
        // Keys come back in sorted order.
        let unknown = unknown_keys(&t, true);
        assert_eq!(unknown.len(), 2);
        assert_eq!(unknown[0].path, "chsip");
        assert_eq!(unknown[0].suggestion.as_deref(), Some("cship"));
        assert_eq!(unknown[1].path, "model");
        assert!(unknown[1].top_level_module);
    }

    #[test]
    fn test_json_status_line_states() {
        let wiring = |text: &str| json_status_line(&serde_json::from_str(text).unwrap());
        assert_eq!(
            wiring(r#"{"statusLine":{"type":"command","command":"cship --config x"}}"#),
            Wiring::Cship("cship".into())
        );
        assert_eq!(
            wiring(
                r#"{"statusLine":{"type":"command","command":"\"C:\\Program Files\\cship.exe\""}}"#
            ),
            Wiring::Cship(r"C:\Program Files\cship.exe".into())
        );
        assert!(matches!(
            wiring(r#"{"statusLine":{"type":"command","command":"starship statusline"}}"#),
            Wiring::Other(_)
        ));
        assert!(matches!(
            wiring(r#"{"statusLine":{"command":"cship"}}"#),
            Wiring::Other(_)
        ));
        assert_eq!(wiring(r#"{"model":"opus"}"#), Wiring::NotSet);
    }

    #[test]
    fn test_managed_settings_override_the_user_file_and_are_only_reported() {
        let dir = tempfile::tempdir().unwrap();
        let managed = dir.path().join("managed-settings.json");
        let user = dir.path().join("settings.json");
        let status_line =
            |command| format!(r#"{{"statusLine":{{"type":"command","command":"{command}"}}}}"#);
        std::fs::write(&managed, status_line("corp-line")).unwrap();
        std::fs::write(&user, status_line("cship")).unwrap();

        let ClaudeCode { checks, wired, .. } = check_claude_code(&[
            (Scope::Managed, managed.clone()),
            (Scope::User, user.clone()),
        ]);

        assert!(!wired);
        assert_eq!(checks[0].status, Status::Warn);
        assert!(checks[0].message.contains(&managed.display().to_string()));
        assert!(checks[0].message.contains(&user.display().to_string()));
        assert_eq!(checks[0].fix.as_deref(), Some(MANAGED_FIX));
        assert_eq!(checks[1].status, Status::Ok);
    }

    #[test]
    fn test_codex_status_line_states() {
        let wiring = |text: &str| codex_status_line(&parse(text));
        let wired = "[tui]\nstatus_line_provider = { server = \"cship\", tool = \"statusline\" }\n[mcp_servers.cship]\ncommand = \"cship\"\n";
        assert_eq!(wiring(wired).0, Wiring::Cship("cship".into()));
        assert!(wiring(wired).1.is_empty());
        assert_eq!(wiring("model = \"x\"\n").0, Wiring::NotSet);
        assert!(matches!(
            wiring("[tui]\nstatus_line_provider = { server = \"other\" }\n").0,
            Wiring::Other(_)
        ));
        assert!(matches!(
            wiring("[tui]\nstatus_line_provider = { server = \"cship\" }\n").0,
            Wiring::Broken(_)
        ));
        let flag_off = format!("[features]\ntui_extensions_statusline = false\n{wired}");
        assert_eq!(wiring(&flag_off).1.len(), 1);
    }

    #[test]
    fn test_one_line_joins_first_and_last() {
        assert_eq!(one_line("a\n  |\n  b  \n"), "a: b");
        assert_eq!(one_line("only"), "only");
    }

    #[test]
    fn test_key_path_quotes_non_bare_keys() {
        assert_eq!(
            key_path("cship.account.labels", "My Org"),
            "cship.account.labels.\"My Org\""
        );
        assert_eq!(key_path("", "cship"), "cship");
    }
}
