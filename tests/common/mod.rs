//! Helpers shared by the integration test files in `tests/`. Each test
//! file is its own binary and uses only some of them, hence `dead_code`.
#![allow(dead_code)]

use assert_cmd::Command;
use assert_cmd::cargo_bin_cmd;

/// Every `cship` subprocess spawned by these tests gets an isolated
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
/// credential would be readable/writable by every test.
pub fn isolated_config_dir() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("cship-cli-test-{}-{n}", std::process::id()))
}

pub fn cship() -> Command {
    let mut cmd = cargo_bin_cmd!("cship");
    let isolated = isolated_config_dir();
    cmd.env("CLAUDE_CONFIG_DIR", &isolated);
    cmd.env("CLAUDE_HOME", &isolated);
    cmd
}

pub const PROVIDER_VARS: [&str; 3] = [
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
];

pub const ACCOUNT_CONFIG: &str = "tests/fixtures/account_provider.toml";

/// Seeds the shared usage state file in `config_dir` the way a successful
/// usage API fetch would leave it: opus from `seven_day_opus`, Fable from the
/// `limits` list. No credential exists under the isolated config dir, so the
/// binary shows this recent snapshot without fetching (the unreadable-credential
/// grace path).
pub fn seed_usage_state_with_fable(config_dir: &std::path::Path) {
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

pub fn write_in(home: &std::path::Path, rel: &str, text: &str) {
    let path = home.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub fn read_json(path: &std::path::Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A temp home for `cship doctor`, with a valid `~/.config/cship.toml`.
pub fn doctor_home() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write_in(
        dir.path(),
        ".config/cship.toml",
        "[cship]\nlines = [\"$cship.model\"]\n",
    );
    std::fs::create_dir_all(dir.path().join("empty-bin")).unwrap();
    dir
}

/// Run `cship doctor` with every home and install location in `home`, from
/// `home` as the current directory, and `PATH` set to an empty directory so a
/// bare `cship` never resolves to a real install. Returns stdout and the exit
/// code.
pub fn run_doctor(home: &std::path::Path) -> (String, i32) {
    run_doctor_with(home, None)
}

/// The managed settings file doctor reads in tests, in place of the machine's
/// real one. Absent unless a test writes it.
pub fn managed_settings(home: &std::path::Path) -> std::path::PathBuf {
    home.join("managed").join("managed-settings.json")
}

/// [`run_doctor`] with `CLAUDE_CONFIG_DIR` set to `config_dir`, or removed.
pub fn run_doctor_with(
    home: &std::path::Path,
    config_dir: Option<&std::path::Path>,
) -> (String, i32) {
    run_doctor_from(home, home, config_dir)
}

/// [`run_doctor_with`] started from `cwd` instead of `home`.
pub fn run_doctor_from(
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

/// Run `cship uninstall` with every home and install location in `home`, and
/// `CLAUDE_CONFIG_DIR` set to `config_dir`. Returns stdout.
pub fn run_uninstall(home: &std::path::Path, config_dir: &std::path::Path) -> String {
    run_uninstall_in(home, config_dir, home)
}

/// [`run_uninstall`] from the working directory `cwd`, so a relative
/// `config_dir` resolves against it.
pub fn run_uninstall_in(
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
