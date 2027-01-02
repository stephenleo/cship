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

// ── cship preset --preview ────────────────────────────────────────────────────

/// Run `cship preset <args>` from an empty `home`, with `PATH` set to `home/bin`.
fn preview(home: &std::path::Path, args: &[&str]) -> String {
    let output = cship()
        .arg("preset")
        .args(args)
        .current_dir(home)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CLAUDE_HOME", home)
        .env("PATH", home.join("bin"))
        .env_remove("CSHIP_ACCOUNT")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// `text` without its SGR color sequences.
fn plain(text: &str) -> String {
    let mut parts = text.split('\x1b');
    let mut out = parts.next().unwrap_or("").to_string();
    for part in parts {
        out.push_str(part.split_once('m').map_or(part, |(_, rest)| rest));
    }
    out
}

/// The lines printed for `name`: from its heading to the next blank line.
fn section<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let heading = format!("{name}  ");
    text.lines()
        .skip_while(|l| !l.starts_with(&heading))
        .take_while(|l| !l.is_empty())
        .collect()
}

#[test]
fn test_preset_preview_renders_one_preset_with_the_sample_session() {
    let home = tempfile::tempdir().unwrap();
    let stdout = plain(&preview(home.path(), &["minimal", "--preview"]));
    assert_eq!(
        stdout,
        "minimal  One row: model, cost and context bar with named-colour thresholds.\n\
         Sonnet  $0.00  ░░░░░░░░░░ 6%\n\n"
    );
    assert_eq!(
        std::fs::read_dir(home.path()).unwrap().count(),
        0,
        "a preview writes no file"
    );
}

#[test]
fn test_preset_preview_renders_every_preset_and_names_missing_starship() {
    let home = tempfile::tempdir().unwrap();
    let stdout = plain(&preview(home.path(), &["--preview"]));
    let note = "(starship is not on PATH, so its part of this preset is empty)";
    for name in PRESET_NAMES {
        let lines = section(&stdout, name);
        assert!(lines.len() >= 2, "no rows for {name}: {stdout}");
        let body = lines[1..].join("\n");
        assert!(body.contains("Sonnet"), "{name}: {body}");
        let currency = if name == "cost-guardian" { "£" } else { "$" };
        assert!(body.contains(&format!("{currency}0.00")), "{name}: {body}");
        assert!(body.contains('░') || body.contains('○'), "{name}: {body}");
        // These three lay out native modules only.
        let needs_starship = !["minimal", "cost-guardian", "material-hex"].contains(&name);
        assert_eq!(lines.contains(&note), needs_starship, "{name}: {body}");
    }
    assert_eq!(
        std::fs::read_dir(home.path()).unwrap().count(),
        0,
        "a preview writes no file"
    );
}

/// Starship runs when it is on `PATH`, in the directory the preview was started
/// from: the sample session's directory does not exist.
#[cfg(unix)]
#[test]
fn test_preset_preview_runs_starship_when_on_path() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    common::write_in(
        home.path(),
        "bin/starship",
        "#!/bin/sh\nprintf 'fake-%s:%s' \"$2\" \"${PWD##*/}\"\n",
    );
    std::fs::set_permissions(
        home.path().join("bin/starship"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let stdout = plain(&preview(home.path(), &["git-aware", "--preview"]));
    let here = home.path().file_name().unwrap().to_str().unwrap();
    assert!(
        stdout.contains(&format!("fake-directory:{here}")),
        "{stdout}"
    );
    assert!(!stdout.contains("is not on PATH"), "{stdout}");
}

#[test]
fn test_preset_preview_cannot_write_or_list() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cship.toml");
    for args in [
        vec!["minimal", "--preview", "-o", path.to_str().unwrap()],
        vec!["--preview", "-o", path.to_str().unwrap()],
        vec!["--preview", "--list"],
    ] {
        cship()
            .arg("preset")
            .args(&args)
            .assert()
            .failure()
            .stdout("")
            .stderr(predicate::str::contains("cannot be used with"));
    }
    assert!(!path.exists());
}
