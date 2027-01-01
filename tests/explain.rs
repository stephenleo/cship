//! `cship explain`.

mod common;
use common::cship;

// ── Story 3.1: cship explain integration tests ────────────────────────────

#[test]
fn test_explain_with_stdin_json_shows_module_names() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    let output = cship()
        .args(["explain"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("cship.model"),
        "expected 'cship.model' in explain output: {stdout}"
    );
}

#[test]
fn test_explain_with_stdin_json_shows_config_line() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    let output = cship()
        .args(["explain"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("using config:"),
        "expected 'using config:' in explain output: {stdout}"
    );
}

#[test]
fn test_explain_with_config_flag() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    let output = cship()
        .args(["explain", "--config", "tests/fixtures/minimal.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("cship.model"),
        "expected module names in explain output: {stdout}"
    );
}

#[test]
fn test_explain_no_stdin_uses_embedded_fallback() {
    // Invoke without piped stdin — process spawned without write_stdin uses TTY detection
    // which triggers the embedded fallback path in load_context()
    let output = cship().args(["explain"]).output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("cship.model"),
        "expected module names from embedded fallback: {stdout}"
    );
    assert!(
        stdout.contains("using config:"),
        "expected config line from embedded fallback: {stdout}"
    );
    // Verify embedded sample_context.json values are actually rendered (model = "Sonnet")
    assert!(
        stdout.contains("Sonnet"),
        "expected 'Sonnet' from embedded sample context: {stdout}"
    );
}

// ── Story 3.2: per-module error hints integration tests ───────────────────

#[test]
fn test_explain_shows_warning_for_disabled_module() {
    // Pipe a minimal JSON with no model data + use config that disables model
    let json = r#"{"model":null}"#;
    let output = cship()
        .args(["explain", "--config", "tests/fixtures/disabled-model.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains('⚠'),
        "expected '⚠' warning indicator in explain output: {stdout}"
    );
    // AC5: verify disabled-specific hint text appears with the actual section name
    assert!(
        stdout.contains("disabled"),
        "expected 'disabled' in hint section: {stdout}"
    );
    assert!(
        stdout.contains("[cship.model]"),
        "expected specific section '[cship.model]' in remediation hint: {stdout}"
    );
}
