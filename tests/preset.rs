//! `cship preset`.

use predicates::prelude::*;

mod common;
use common::cship;

// ── cship preset ──────────────────────────────────────────────────────────────

const PRESET_NAMES: [&str; 8] = [
    "default",
    "hero",
    "minimal",
    "git-aware",
    "cost-guardian",
    "material-hex",
    "tokyo-night",
    "nerd-fonts",
];

#[test]
fn test_preset_list_shows_every_preset() {
    let output = cship().args(["preset", "--list"]).output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), PRESET_NAMES.len(), "{stdout}");
    for (line, name) in stdout.lines().zip(PRESET_NAMES) {
        assert!(line.starts_with(name), "expected {name} in {line:?}");
        assert!(
            line[name.len()..].trim().len() > 10,
            "expected a description for {name}: {line:?}"
        );
    }
}

#[test]
fn test_preset_name_prints_toml_that_renders() {
    let dir = tempfile::tempdir().unwrap();
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    for name in PRESET_NAMES {
        let output = cship().args(["preset", name]).output().unwrap();
        assert!(output.status.success(), "preset {name} failed");
        let toml = String::from_utf8(output.stdout).unwrap();
        // A CRLF checkout (Git on Windows) embeds the presets with CRLF.
        assert!(
            toml.replace("\r\n", "\n")
                .starts_with(&format!("# cship preset: {name}\n")),
            "{toml}"
        );
        assert!(toml.contains("[cship]"), "{toml}");

        // The printed config drives a real render.
        let path = dir.path().join(name).join("cship.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &toml).unwrap();
        let rendered = cship()
            .args(["--config", path.to_str().unwrap()])
            .write_stdin(json.clone())
            .output()
            .unwrap();
        assert!(rendered.status.success(), "render with {name} failed");
        let stdout = String::from_utf8(rendered.stdout).unwrap();
        assert!(stdout.contains("Opus"), "preset {name} rendered {stdout:?}");
    }
}

#[test]
fn test_preset_unknown_name_fails_without_stdout() {
    cship()
        .args(["preset", "no-such-preset"])
        .assert()
        .failure()
        .stdout("")
        .stderr(predicate::str::contains("possible values"));
}

#[test]
fn test_preset_output_writes_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/cship.toml");
    cship()
        .args(["preset", "minimal", "-o", path.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("Wrote preset minimal"));
    let printed = cship().args(["preset", "minimal"]).output().unwrap().stdout;
    assert_eq!(std::fs::read(&path).unwrap(), printed);
}

#[test]
fn test_preset_output_refuses_existing_file_without_force() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cship.toml");
    std::fs::write(&path, "# mine\n").unwrap();
    cship()
        .args(["preset", "hero", "-o", path.to_str().unwrap()])
        .assert()
        .failure()
        .stdout(predicate::str::contains("--force"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# mine\n");
    let entries = std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(entries, 1, "no backup or temp file is left behind");
}

#[test]
fn test_preset_output_force_replaces_and_backs_up() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cship.toml");
    std::fs::write(&path, "# mine\n").unwrap();
    cship()
        .args(["preset", "hero", "-o", path.to_str().unwrap(), "--force"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Backup:"));
    let printed = cship().args(["preset", "hero"]).output().unwrap().stdout;
    assert_eq!(std::fs::read(&path).unwrap(), printed);
    let backups: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with("cship.toml.cship-backup-"))
        .collect();
    assert_eq!(backups.len(), 1, "{backups:?}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join(&backups[0])).unwrap(),
        "# mine\n"
    );
}

#[test]
fn test_preset_force_requires_output() {
    cship()
        .args(["preset", "hero", "--force"])
        .assert()
        .failure()
        .stdout("");
}
