//! Antigravity CLI (`agy`) statusLine input.

mod common;
use common::{
    ACCOUNT_CONFIG, PROVIDER_VARS, cship, isolated_config_dir, seed_usage_state_with_fable,
};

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
