//! Starship passthrough, the passthrough cache, `CSHIP_*` env vars, and the
//! Oh My Posh prompt passthrough (`$omp_prompt`).

use predicates::prelude::*;

mod common;
use common::cship;

// ── Story 4.1: Starship passthrough integration tests ─────────────────────

fn starship_available() -> bool {
    std::process::Command::new("starship")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn test_passthrough_directory_renders_when_starship_installed() {
    if !starship_available() {
        return; // skip silently in environments without starship
    }
    // Use a real workspace.current_dir (/tmp) so starship can spawn correctly (AC2).
    let json = r#"{"session_id":"test","cwd":"/tmp","transcript_path":"/tmp/t.jsonl","version":"1.0","exceeds_200k_tokens":false,"model":{"id":"claude-opus-4-6","display_name":"Opus"},"workspace":{"current_dir":"/tmp","project_dir":"/tmp"},"output_style":{"name":"default"},"cost":{"total_cost_usd":0.0}}"#;
    let output = cship()
        .args(["--config", "tests/fixtures/passthrough_directory.toml"])
        .write_stdin(json)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.trim().is_empty(),
        "expected non-empty output from $directory passthrough: {stdout:?}"
    );
}

#[test]
fn test_native_renders_alongside_passthrough_not_installed() {
    // sample_starship.toml: lines = ["$cship.model $git_branch", "$cship.cost"]
    // Native $cship.model renders "Opus" regardless of whether starship is present.
    // Passthrough $git_branch renders via starship (or None silently). No panic, exit 0.
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    cship()
        .args(["--config", "tests/fixtures/sample_starship.toml"])
        .write_stdin(json)
        .assert()
        .success()
        .stdout(predicate::str::contains("Opus"));
}

// ── Story 4.2: Cache and CSHIP_* env var integration tests ────────────────

// Unix-only: faking a `starship` binary requires a +x shell script, which has no
// simple equivalent on Windows (Command::new resolves only .exe, not .cmd/.bat).
#[cfg(unix)]
#[test]
fn test_passthrough_env_vars_injected_via_cship_model() {
    // Create a fake starship script that echoes $CSHIP_MODEL to stdout.
    // Uses .env("PATH", ...) on the cship subprocess rather than mutating
    // the test process's global PATH — safe for parallel test execution.
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let dir = std::env::temp_dir().join("cship_inttest_cship_env");
    fs::create_dir_all(&dir).unwrap();
    let script = dir.join("starship");
    fs::write(&script, "#!/bin/sh\nprintf '%s' \"$CSHIP_MODEL\"\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

    let json = r#"{"session_id":"test","cwd":"/tmp","transcript_path":"/tmp/cship_inttest_tp.jsonl","version":"1.0","exceeds_200k_tokens":false,"model":{"id":"claude-opus-4-6","display_name":"IntTestModel"},"workspace":{"current_dir":"/tmp","project_dir":"/tmp"},"output_style":{"name":"default"},"cost":{"total_cost_usd":0.0}}"#;

    let result = cship()
        .args(["--config", "tests/fixtures/passthrough_only.toml"])
        .env("PATH", dir.to_str().unwrap())
        .write_stdin(json)
        .output()
        .unwrap();

    let _ = fs::remove_dir_all(&dir);
    // Clean up cache file and directory written during this test
    let _ = fs::remove_file("/tmp/cship/cship_inttest_tp-starship-git_branch");
    let _ = fs::remove_dir("/tmp/cship");

    assert!(result.status.success());
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(
        stdout.contains("IntTestModel"),
        "expected CSHIP_MODEL value 'IntTestModel' in passthrough output: {stdout:?}"
    );
}

#[test]
fn test_cache_hit_does_not_spawn_subprocess() {
    // Pre-write a cache file at the expected path, then verify cship returns it
    // without needing starship installed. Uses .env("PATH", ...) on the cship
    // subprocess to block starship lookup — safe for parallel test execution.
    use std::fs;

    // Cache path: {dirname(transcript_path)}/cship/{stem}-starship-{module}
    // transcript_path = "/tmp/cship_cache_inttest.jsonl"
    // → /tmp/cship/cship_cache_inttest-starship-git_branch
    let cache_dir = std::path::Path::new("/tmp/cship");
    fs::create_dir_all(cache_dir).unwrap();
    let cache_file = cache_dir.join("cship_cache_inttest-starship-git_branch");
    fs::write(&cache_file, "cached-branch-value").unwrap();

    let json = r#"{"session_id":"test","cwd":"/tmp","transcript_path":"/tmp/cship_cache_inttest.jsonl","version":"1.0","exceeds_200k_tokens":false,"model":{"id":"claude-opus-4-6","display_name":"Opus"},"workspace":{"current_dir":"/tmp","project_dir":"/tmp"},"output_style":{"name":"default"},"cost":{"total_cost_usd":0.0}}"#;

    let result = cship()
        .args(["--config", "tests/fixtures/passthrough_only.toml"])
        // Block starship subprocess to prove the cached value is used instead
        .env("PATH", "/nonexistent_cship_test_dir_42")
        .write_stdin(json)
        .output()
        .unwrap();

    let _ = fs::remove_file(&cache_file);
    let _ = fs::remove_dir(cache_dir);

    assert!(result.status.success());
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(
        stdout.contains("cached-branch-value"),
        "expected cached value in output (no subprocess needed): {stdout:?}"
    );
}

// ── Oh My Posh prompt passthrough ($omp_prompt) ──────────────────────────

/// Session JSON for `$omp_prompt` tests: `cwd`, `workspace.current_dir` and the
/// transcript (so the passthrough cache) all live in `dir`.
fn omp_session_json(dir: &std::path::Path) -> String {
    let d = dir.to_str().unwrap().replace('\\', "\\\\");
    format!(
        r#"{{"session_id":"omp","cwd":"{d}","transcript_path":"{d}/t.jsonl","version":"1.0","model":{{"id":"claude-opus-4-6","display_name":"Opus"}},"workspace":{{"current_dir":"{d}","project_dir":"{d}"}},"cost":{{"total_cost_usd":0.0}}}}"#
    )
}

/// Writes a fake `oh-my-posh` into `dir/bin` that records its arguments, working
/// directory, `$CSHIP_MODEL`, `$COLUMNS` and `$LINES` into `dir/args.txt`, then runs `body`.
#[cfg(unix)]
fn fake_oh_my_posh(dir: &std::path::Path, body: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = bin.join("oh-my-posh");
    let record = dir.join("args.txt");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\n\
             for a in \"$@\"; do printf 'arg=%s\\n' \"$a\"; done > '{rec}'\n\
             printf 'cwd=%s\\nmodel=%s\\ncolumns=%s\\nlines=%s\\n' \"$(pwd -P)\" \"$CSHIP_MODEL\" \"$COLUMNS\" \"$LINES\" >> '{rec}'\n\
             {body}\n",
            rec = record.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

// Prints a two-line prompt with a console title, `final_space` and the input
// line, the way `oh-my-posh print primary --shell generic` does.
#[cfg(unix)]
const FAKE_OMP_PROMPT: &str = r"printf '\033[34mrepo\033[0m \033[32mmain\033[0m\n\033[35m\342\235\257\033[0m \033]0;generic in repo\007'";

#[cfg(unix)]
#[test]
fn test_omp_prompt_renders_flattened_prompt_and_passes_args() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let theme = root.join("theme.omp.json");
    std::fs::write(&theme, "{}").unwrap();
    let bin = fake_oh_my_posh(&root, FAKE_OMP_PROMPT);
    let config = root.join("cship.toml");
    std::fs::write(
        &config,
        format!(
            "[cship]\nlines = [\"$omp_prompt $cship.model\"]\n\n[cship.omp_prompt]\nconfig = '{}'\n",
            theme.display()
        ),
    )
    .unwrap();

    let output = cship()
        .args(["--config", config.to_str().unwrap()])
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        // Oh My Posh pads right-aligned blocks to $COLUMNS, so cship must not pass it on.
        .env("COLUMNS", "80")
        .env("LINES", "24")
        .write_stdin(omp_session_json(&root))
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "\x1b[34mrepo\x1b[0m \x1b[32mmain\x1b[0m Opus\n",
        "title, input line and trailing space must be stripped"
    );

    let record = std::fs::read_to_string(root.join("args.txt")).unwrap();
    let expected = format!(
        "arg=print\narg=primary\narg=--shell=generic\narg=--pwd={r}\narg=--config={t}\ncwd={r}\nmodel=Opus\ncolumns=\nlines=\n",
        r = root.display(),
        t = theme.display()
    );
    assert_eq!(record, expected);
}

#[cfg(unix)]
#[test]
fn test_omp_prompt_keep_input_line_joins_all_lines() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let bin = fake_oh_my_posh(&root, FAKE_OMP_PROMPT);
    let config = root.join("cship.toml");
    std::fs::write(
        &config,
        "[cship]\nlines = [\"$omp_prompt\"]\n\n[cship.omp_prompt]\nkeep_input_line = true\n",
    )
    .unwrap();

    let output = cship()
        .args(["--config", config.to_str().unwrap()])
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env_remove("POSH_THEME")
        .write_stdin(omp_session_json(&root))
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "\x1b[34mrepo\x1b[0m \x1b[32mmain\x1b[0m \x1b[35m\u{276f}\x1b[0m\n"
    );
    // No `[cship.omp_prompt] config` and no POSH_THEME: no --config is passed.
    let record = std::fs::read_to_string(root.join("args.txt")).unwrap();
    assert!(!record.contains("--config"), "{record}");
}

#[cfg(unix)]
#[test]
fn test_omp_prompt_nonzero_exit_renders_nothing_but_other_modules() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let bin = fake_oh_my_posh(&root, "printf 'partial'; exit 3");
    let config = root.join("cship.toml");
    std::fs::write(
        &config,
        "[cship]\nlines = [\"$omp_prompt\", \"$cship.model\"]\n",
    )
    .unwrap();

    cship()
        .args(["--config", config.to_str().unwrap()])
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env_remove("POSH_THEME")
        .env("RUST_LOG", "warn")
        .write_stdin(omp_session_json(&root))
        .assert()
        .success()
        .stdout("Opus\n")
        .stderr(predicate::str::contains("omp_prompt"));
}

#[cfg(unix)]
#[test]
fn test_omp_prompt_missing_config_file_warns_and_skips_subprocess() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let bin = fake_oh_my_posh(&root, FAKE_OMP_PROMPT);
    let config = root.join("cship.toml");
    std::fs::write(
        &config,
        "[cship]\nlines = [\"$omp_prompt $cship.model\"]\n\n[cship.omp_prompt]\nconfig = '/nonexistent_cship/theme.omp.json'\n",
    )
    .unwrap();

    cship()
        .args(["--config", config.to_str().unwrap()])
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("RUST_LOG", "warn")
        .write_stdin(omp_session_json(&root))
        .assert()
        .success()
        .stdout(" Opus\n")
        .stderr(predicate::str::contains("not found"));
    assert!(!root.join("args.txt").exists(), "oh-my-posh must not run");
}

#[test]
fn test_omp_prompt_missing_binary_renders_nothing_and_keeps_other_modules() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let config = root.join("cship.toml");
    std::fs::write(
        &config,
        "[cship]\nlines = [\"$omp_prompt\", \"$cship.model $omp_prompt$cship.cost\"]\n",
    )
    .unwrap();

    cship()
        .args(["--config", config.to_str().unwrap()])
        .env("PATH", root.join("no-bin"))
        .env_remove("POSH_THEME")
        .env("RUST_LOG", "warn")
        .write_stdin(omp_session_json(&root))
        .assert()
        .success()
        .stdout("Opus $0.00\n")
        .stderr(predicate::str::contains("WARN").not());
}
