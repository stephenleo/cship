//! The usage_limits and account modules: stdin rate limits, third-party API
//! providers, and model-scoped weekly limits.

mod common;
use common::{ACCOUNT_CONFIG, PROVIDER_VARS, cship, seed_usage_state_with_fable};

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
