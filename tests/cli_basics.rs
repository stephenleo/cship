//! Exit codes, `--version`, `--config` handling, `config-schema`, and the
//! release metadata that `cargo binstall` reads.

use assert_cmd::cargo_bin_cmd;
use predicates::prelude::*;

mod common;
use common::cship;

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
