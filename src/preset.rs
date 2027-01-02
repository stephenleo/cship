//! `cship preset`: print, preview or write one of the built-in configs.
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
            // A CRLF checkout (Git on Windows) leaves a `\r` that `lines()`
            // may not strip from every line.
            .map(|l| l.trim_end_matches('\r'))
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

/// `cship preset [name] --preview`: print each preset's name and description,
/// then its rows rendered with the sample session `cship explain` embeds.
///
/// The preview reads no credential, calls no usage API and writes no cache.
#[cfg(not(target_arch = "wasm32"))]
pub fn preview(name: Option<&str>) {
    let ctx = preview_context();
    for preset in PRESETS.iter().filter(|p| name.is_none_or(|n| n == p.name)) {
        println!("{}  {}", preset.name, preset.description());
        let cfg = preview_config(preset);
        let lines = cfg.lines.as_deref().unwrap_or(&[]);
        let rows = crate::renderer::render(lines, &ctx, &cfg);
        if !rows.is_empty() {
            println!("{rows}");
        }
        for tool in missing_tools(&cfg) {
            println!("({tool} is not on PATH, so its part of this preset is empty)");
        }
        println!();
    }
}

/// The embedded sample session, adjusted for a preview.
#[cfg(not(target_arch = "wasm32"))]
fn preview_context() -> crate::context::Context {
    let mut ctx: crate::context::Context = serde_json::from_str(crate::explain::SAMPLE_CONTEXT)
        .expect("embedded sample_context.json must be valid — this is a compile-time guarantee");
    // No transcript: nothing reads or writes the passthrough cache, and the
    // usage limits and account lookups are not tied to a session.
    ctx.transcript_path = None;
    // The sample directory does not exist, so Starship and Oh My Posh could not
    // start there. Run them where the preview was started instead.
    let here = std::env::current_dir()
        .ok()
        .map(|dir| dir.to_string_lossy().into_owned());
    if let Some(workspace) = ctx.workspace.as_mut() {
        workspace.current_dir = here.clone();
    }
    ctx.cwd = here;
    ctx
}

/// The preset's config, with everything that needs the user's login turned off.
#[cfg(not(target_arch = "wasm32"))]
fn preview_config(preset: &Preset) -> crate::config::CshipConfig {
    let mut cfg = crate::config::parse_cship_toml(preset.toml)
        .expect("built-in presets parse — checked by a unit test");
    cfg.usage_limits
        .get_or_insert_with(Default::default)
        .stdin_only = Some(true);
    cfg.account.get_or_insert_with(Default::default).disabled = Some(true);
    cfg
}

/// The prompt tools `cfg`'s layout needs that are not on `PATH`.
#[cfg(not(target_arch = "wasm32"))]
fn missing_tools(cfg: &crate::config::CshipConfig) -> Vec<&'static str> {
    let tokens = crate::renderer::layout_token_names(cfg);
    // Every token that is neither native nor Oh My Posh is a Starship one.
    let needs_starship = tokens
        .iter()
        .any(|t| t != "omp_prompt" && !t.starts_with("cship."));
    let needs_omp = tokens.iter().any(|t| t == "omp_prompt");
    [("starship", needs_starship), ("oh-my-posh", needs_omp)]
        .into_iter()
        .filter(|&(tool, needed)| needed && crate::doctor::resolve_program(tool).is_none())
        .map(|(tool, _)| tool)
        .collect()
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
    match write(preset, path, force, crate::clock::now_epoch()) {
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

/// Write `preset` to `path`. An existing file is only replaced with `force`,
/// and is first copied to `<path>.cship-backup-<now>` (with a `-1`, `-2`, ...
/// suffix if that name is taken), which is returned. A symlink at `path` is
/// written through, so the link stays a link; a dangling one counts as an
/// existing file.
pub(crate) fn write(
    preset: &Preset,
    path: &Path,
    force: bool,
    now: u64,
) -> Result<Option<PathBuf>, String> {
    // symlink_metadata so a dangling symlink still counts as existing.
    let exists = std::fs::symlink_metadata(path).is_ok();
    if exists && !force {
        return Err(format!(
            "{} already exists. Pass --force to replace it (the current file is backed up first).",
            path.display()
        ));
    }
    let target = resolve_symlinks(path)?;
    if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let target_meta = std::fs::metadata(&target).ok();
    let backup = match target_meta {
        Some(_) => Some(backup(&target, path, now)?),
        None => None,
    };
    // Write to a sibling temp file of the real target and rename, so a failure
    // never leaves a half-written config behind.
    let tmp = sibling(&target, &format!("cship-tmp-{}", std::process::id()));
    if let Err(e) = std::fs::write(&tmp, preset.toml) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("cannot write {}: {e}", tmp.display()));
    }
    #[cfg(unix)]
    if let Some(meta) = &target_meta {
        // Keep the replaced file's mode (e.g. 0600) on the new file.
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    std::fs::rename(&tmp, &target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot replace {}: {e}", target.display())
    })?;
    Ok(backup)
}

/// Follow symlinks at `path` to the file they finally name, which may not
/// exist (a dangling link). A path that is not a symlink is returned as is.
fn resolve_symlinks(path: &Path) -> Result<PathBuf, String> {
    let mut current = path.to_path_buf();
    for _ in 0..40 {
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let link = std::fs::read_link(&current)
                    .map_err(|e| format!("cannot read symlink {}: {e}", current.display()))?;
                current = match current.parent() {
                    Some(dir) if link.is_relative() => dir.join(link),
                    _ => link,
                };
            }
            _ => return Ok(current),
        }
    }
    Err(format!("too many levels of symlinks at {}", path.display()))
}

/// Copy `source` to a new `<path>.cship-backup-<now>[-N]`, never overwriting
/// an earlier backup.
// `File` has no `Drop` impl on wasm32, where the browser build never writes files.
#[cfg_attr(target_arch = "wasm32", allow(clippy::drop_non_drop))]
fn backup(source: &Path, path: &Path, now: u64) -> Result<PathBuf, String> {
    let base = format!("cship-backup-{now}");
    let mut n = 0u32;
    loop {
        let name = if n == 0 {
            sibling(path, &base)
        } else {
            sibling(path, &format!("{base}-{n}"))
        };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&name)
        {
            Ok(mut file) => {
                let copied = std::fs::File::open(source)
                    .and_then(|mut src| std::io::copy(&mut src, &mut file));
                return match copied {
                    Ok(_) => Ok(name),
                    Err(e) => {
                        drop(file);
                        let _ = std::fs::remove_file(&name);
                        Err(format!("cannot write backup {}: {e}", name.display()))
                    }
                };
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 10_000 => n += 1,
            Err(e) => return Err(format!("cannot write backup {}: {e}", name.display())),
        }
    }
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
    use crate::doc_blocks::{lf, toml_blocks};

    const SAMPLE_INPUT: &str = include_str!("../tests/fixtures/sample_input_full.json");
    const SHOWCASE: &str = include_str!("../docs/showcase.md");
    const README: &str = include_str!("../README.md");

    /// The TOML after the header comment block, with LF line endings.
    fn body(toml: &str) -> String {
        let toml = lf(toml);
        let header_len: usize = toml
            .split_inclusive('\n')
            .take_while(|l| l.starts_with('#') || l.trim().is_empty())
            .map(str::len)
            .sum();
        toml[header_len..].to_string()
    }

    #[test]
    fn helpers_tolerate_crlf() {
        let toml = "# cship preset: x\r\n# One line.\r\n\r\n[cship]\r\nlines = []\r\n";
        assert_eq!(body(toml), "[cship]\nlines = []\n");
        let preset = Preset { name: "x", toml };
        assert_eq!(preset.description(), "One line.");
        let doc = "intro\r\n```toml\r\n[cship]\r\nlines = []\r\n```\r\n";
        assert_eq!(toml_blocks(doc), vec!["[cship]\nlines = []\n".to_string()]);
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
        let blocks = toml_blocks(SHOWCASE);
        for preset in PRESETS.iter().filter(|p| p.name != "default") {
            assert!(
                blocks.contains(&body(preset.toml)),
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
        let blocks = toml_blocks(README);
        for block in blocks.iter().filter(|block| block.contains("[cship]")) {
            let preset = PRESETS
                .iter()
                .find(|p| &body(p.toml) == block)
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
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.contains("cship-tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn write_twice_in_the_same_second_keeps_the_first_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cship.toml");
        std::fs::write(&path, "mine").unwrap();
        let first = write(find("hero").unwrap(), &path, true, 7)
            .unwrap()
            .expect("first backup");
        let second = write(find("minimal").unwrap(), &path, true, 7)
            .unwrap()
            .expect("second backup");
        assert_eq!(first, dir.path().join("cship.toml.cship-backup-7"));
        assert_eq!(second, dir.path().join("cship.toml.cship-backup-7-1"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "mine");
        assert_eq!(
            std::fs::read_to_string(&second).unwrap(),
            find("hero").unwrap().toml
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            find("minimal").unwrap().toml
        );
    }

    #[cfg(unix)]
    #[test]
    fn write_keeps_file_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cship.toml");
        std::fs::write(&path, "mine").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        write(find("hero").unwrap(), &path, true, 7).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn write_through_symlink_keeps_the_link() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("dotfiles/cship.toml");
        std::fs::create_dir_all(real.parent().unwrap()).unwrap();
        std::fs::write(&real, "mine").unwrap();
        let link = dir.path().join("cship.toml");
        std::os::unix::fs::symlink("dotfiles/cship.toml", &link).unwrap();

        let err = write(find("hero").unwrap(), &link, false, 7).unwrap_err();
        assert!(err.contains("--force"), "{err}");

        let backup = write(find("hero").unwrap(), &link, true, 7)
            .unwrap()
            .expect("backup path");
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            std::fs::read_to_string(&real).unwrap(),
            find("hero").unwrap().toml
        );
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), "mine");
    }

    #[cfg(unix)]
    #[test]
    fn write_treats_dangling_symlink_as_existing() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("cship.toml");
        let real = dir.path().join("missing/cship.toml");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let err = write(find("hero").unwrap(), &link, false, 7).unwrap_err();
        assert!(err.contains("--force"), "{err}");
        assert!(!real.exists());

        let backup = write(find("hero").unwrap(), &link, true, 7).unwrap();
        assert_eq!(backup, None);
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            std::fs::read_to_string(&real).unwrap(),
            find("hero").unwrap().toml
        );
    }
}
