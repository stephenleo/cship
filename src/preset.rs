//! `cship preset`: print or write one of the built-in configs.
//!
//! Each preset is a complete `cship.toml` under `presets/`, embedded at build
//! time. The installers write `default` as the starter config; the others are
//! the configs shown on the showcase page (https://cship.dev/showcase).
//!
//! A preset file starts with `# cship preset: <name>` and a one-line
//! `# <description>`, which `cship preset --list` prints.

use std::path::{Path, PathBuf};

/// A built-in config.
pub struct Preset {
    pub name: &'static str,
    /// The full `cship.toml` text, header comment included.
    pub toml: &'static str,
}

impl Preset {
    /// The one-line description: the second header line, without `# `.
    pub fn description(&self) -> &'static str {
        self.toml
            .lines()
            .nth(1)
            .and_then(|l| l.strip_prefix("# "))
            .unwrap_or("")
    }
}

/// Every built-in preset, in the order `--list` shows them.
pub const PRESETS: &[Preset] = &[
    Preset {
        name: "default",
        toml: include_str!("../presets/default.toml"),
    },
    Preset {
        name: "hero",
        toml: include_str!("../presets/hero.toml"),
    },
    Preset {
        name: "minimal",
        toml: include_str!("../presets/minimal.toml"),
    },
    Preset {
        name: "git-aware",
        toml: include_str!("../presets/git-aware.toml"),
    },
    Preset {
        name: "cost-guardian",
        toml: include_str!("../presets/cost-guardian.toml"),
    },
    Preset {
        name: "material-hex",
        toml: include_str!("../presets/material-hex.toml"),
    },
    Preset {
        name: "tokyo-night",
        toml: include_str!("../presets/tokyo-night.toml"),
    },
    Preset {
        name: "nerd-fonts",
        toml: include_str!("../presets/nerd-fonts.toml"),
    },
];

/// The preset called `name`, if there is one.
pub fn find(name: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.name == name)
}

/// `cship preset --list`: one aligned `name  description` row per preset.
pub fn list() -> String {
    let width = PRESETS.iter().map(|p| p.name.len()).max().unwrap_or(0);
    PRESETS
        .iter()
        .map(|p| format!("{:<width$}  {}", p.name, p.description()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Run the subcommand for a preset name already validated by the CLI parser.
/// Prints the preset, or writes it to `output`. Returns the process exit code.
pub fn run(name: &str, output: Option<&Path>, force: bool) -> i32 {
    let Some(preset) = find(name) else {
        // Unreachable through the CLI, which only accepts known names.
        println!("cship preset: unknown preset {name:?}. Run `cship preset --list`.");
        return 1;
    };
    let Some(path) = output else {
        print!("{}", preset.toml);
        return 0;
    };
    match write(preset, path, force, unix_now()) {
        Ok(backup) => {
            println!("✓ Wrote preset {} to {}", preset.name, path.display());
            if let Some(backup) = backup {
                println!("  · Backup: {}", backup.display());
            }
            0
        }
        Err(e) => {
            println!("cship preset: {e}");
            1
        }
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Write `preset` to `path`. An existing file is only replaced with `force`,
/// and is first copied to `<path>.cship-backup-<now>`, which is returned.
pub(crate) fn write(
    preset: &Preset,
    path: &Path,
    force: bool,
    now: u64,
) -> Result<Option<PathBuf>, String> {
    let exists = path.exists();
    if exists && !force {
        return Err(format!(
            "{} already exists. Pass --force to replace it (the current file is backed up first).",
            path.display()
        ));
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let backup = if exists {
        let backup = sibling(path, &format!("cship-backup-{now}"));
        std::fs::copy(path, &backup)
            .map_err(|e| format!("cannot write backup {}: {e}", backup.display()))?;
        Some(backup)
    } else {
        None
    };
    // Write to a sibling temp file and rename, so a failure never leaves a
    // half-written config behind.
    let tmp = sibling(path, "cship-tmp");
    std::fs::write(&tmp, preset.toml)
        .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot replace {}: {e}", path.display())
    })?;
    Ok(backup)
}

/// `path` with `.<suffix>` appended to its file name.
fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(suffix);
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_INPUT: &str = include_str!("../tests/fixtures/sample_input_full.json");
    const SHOWCASE: &str = include_str!("../docs/showcase.md");
    const README: &str = include_str!("../README.md");

    /// The TOML after the header comment block.
    fn body(preset: &Preset) -> &'static str {
        let header_len: usize = preset
            .toml
            .lines()
            .take_while(|l| l.starts_with('#') || l.is_empty())
            .map(|l| l.len() + 1)
            .sum();
        &preset.toml[header_len..]
    }

    #[test]
    fn every_preset_parses_and_renders() {
        let ctx: crate::context::Context = serde_json::from_str(SAMPLE_INPUT).unwrap();
        for preset in PRESETS {
            let cfg = crate::config::parse_cship_toml(preset.toml)
                .unwrap_or_else(|e| panic!("preset {} does not parse: {e}", preset.name));
            let lines = cfg
                .lines
                .as_deref()
                .unwrap_or_else(|| panic!("preset {} has no lines", preset.name));
            assert!(!lines.is_empty(), "preset {} has no lines", preset.name);
            let out = crate::renderer::render(lines, &ctx, &cfg);
            assert!(
                out.contains("Opus"),
                "preset {} did not render the model: {out:?}",
                preset.name
            );
        }
    }

    #[test]
    fn every_preset_has_a_header() {
        for preset in PRESETS {
            let first = preset.toml.lines().next().unwrap_or("");
            assert_eq!(first, format!("# cship preset: {}", preset.name));
            assert!(
                !preset.description().is_empty(),
                "preset {} has no description line",
                preset.name
            );
        }
    }

    #[test]
    fn showcase_presets_match_the_showcase_page() {
        for preset in PRESETS.iter().filter(|p| p.name != "default") {
            assert!(
                SHOWCASE.contains(&format!("```toml\n{}```", body(preset))),
                "docs/showcase.md has no TOML block matching preset {}",
                preset.name
            );
            assert!(
                SHOWCASE.contains(&format!(
                    "cship preset {} -o ~/.config/cship.toml",
                    preset.name
                )),
                "docs/showcase.md does not show the command for preset {}",
                preset.name
            );
        }
    }

    /// The README keeps only some showcase configs. Each `[cship]` TOML block
    /// it does contain must match a preset, with that preset's command shown.
    #[test]
    fn readme_config_blocks_match_presets() {
        let blocks: Vec<&str> = README
            .split("```toml\n")
            .skip(1)
            .filter_map(|rest| rest.split_once("```").map(|(block, _)| block))
            .filter(|block| block.contains("[cship]"))
            .collect();
        for block in blocks {
            let preset = PRESETS
                .iter()
                .find(|p| body(p) == block)
                .unwrap_or_else(|| panic!("README.md config block matches no preset:\n{block}"));
            assert!(
                README.contains(&format!(
                    "cship preset {} -o ~/.config/cship.toml",
                    preset.name
                )),
                "README.md does not show the command for preset {}",
                preset.name
            );
        }
    }

    #[test]
    fn names_are_unique() {
        for (i, p) in PRESETS.iter().enumerate() {
            assert!(PRESETS[i + 1..].iter().all(|q| q.name != p.name));
        }
    }

    #[test]
    fn list_shows_every_name_and_description() {
        let out = list();
        for preset in PRESETS {
            assert!(out.contains(preset.name));
            assert!(out.contains(preset.description()));
        }
    }

    #[test]
    fn write_creates_parent_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/b/cship.toml");
        let backup = write(find("minimal").unwrap(), &path, false, 7).unwrap();
        assert_eq!(backup, None);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            find("minimal").unwrap().toml
        );
    }

    #[test]
    fn write_refuses_existing_file_without_force() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cship.toml");
        std::fs::write(&path, "mine").unwrap();
        let err = write(find("minimal").unwrap(), &path, false, 7).unwrap_err();
        assert!(err.contains("--force"), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
    }

    #[test]
    fn write_with_force_backs_up_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cship.toml");
        std::fs::write(&path, "mine").unwrap();
        let backup = write(find("hero").unwrap(), &path, true, 7).unwrap();
        let backup = backup.expect("backup path");
        assert_eq!(backup, dir.path().join("cship.toml.cship-backup-7"));
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), "mine");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            find("hero").unwrap().toml
        );
        assert!(!dir.path().join("cship.toml.cship-tmp").exists());
    }
}
