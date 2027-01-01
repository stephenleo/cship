//! `cship share`.

use predicates::prelude::*;

mod common;
use common::cship;

// ── cship share ──────────────────────────────────────────────────────────

/// The link for `tests/fixtures/share_starship.toml`. The docs tests decode the
/// same file with the playground's decoder.
fn share_url() -> String {
    let url = std::fs::read_to_string("tests/fixtures/share_url.txt").unwrap();
    format!("{}\n", url.trim_end())
}

#[test]
fn test_share_prints_the_exact_link_and_names_unsupported_modules() {
    cship()
        .args(["share", "--config", "tests/fixtures/share_starship.toml"])
        .assert()
        .success()
        .stdout(share_url())
        .stderr(
            "note: the playground can't render $directory, $cship.git_branch, so they stay empty there\n",
        );
}

#[test]
fn test_share_finds_the_config_from_the_current_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        "tests/fixtures/share_starship.toml",
        dir.path().join("starship.toml"),
    )
    .unwrap();
    let child = dir.path().join("child");
    std::fs::create_dir(&child).unwrap();
    cship()
        .arg("share")
        .current_dir(&child)
        .assert()
        .success()
        .stdout(share_url());
}

#[test]
fn test_share_prints_no_note_when_every_module_renders() {
    cship()
        .args(["share", "--config", "tests/fixtures/minimal.toml"])
        .assert()
        .success()
        .stdout(predicate::str::starts_with(
            "https://cship.dev/playground#config=",
        ))
        .stderr("");
}

#[test]
fn test_share_without_a_config_exits_one() {
    let dir = tempfile::tempdir().unwrap();
    cship()
        .arg("share")
        .current_dir(dir.path())
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("no config file found"));
}

#[test]
fn test_share_with_a_config_that_does_not_parse_exits_one() {
    cship()
        .args(["share", "--config", "tests/fixtures/malformed.toml"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("malformed TOML"));
}
