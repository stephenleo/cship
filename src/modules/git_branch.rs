//! Git branch module: `$cship.git_branch`.
//!
//! Finds the repository of `workspace.current_dir` (falling back to `cwd`) by
//! walking up to the first `.git`, then reads `HEAD`. A `.git` file (worktrees,
//! submodules) is followed through its `gitdir:` line. Never runs `git` and
//! never writes a file. The browser build has no filesystem, so it renders
//! nothing there.
use crate::config::CshipConfig;
use crate::context::Context;
use std::path::{Path, PathBuf};

const DEFAULT_SYMBOL: &str = "⎇ ";
const DEFAULT_STYLE: &str = "bold purple";
const DEFAULT_FORMAT: &str = "[$symbol$branch]($style)";
const DEFAULT_DETACHED_FORMAT: &str = "[$symbol@$branch]($style)";
const DEFAULT_TRUNCATION_SYMBOL: &str = "…";
/// Characters of the commit hash shown for a detached HEAD.
const SHORT_SHA_LEN: usize = 7;

/// What `HEAD` points at.
#[derive(Debug, PartialEq)]
enum Head {
    Branch(String),
    Detached(String),
}

/// Outcome of looking for a repository from a directory.
#[derive(Debug, PartialEq)]
enum Lookup {
    /// No `.git` in the directory or any parent.
    NotRepo,
    /// A `.git` was found but could not be read or parsed.
    Unreadable(String),
    Found(Head),
}

/// Renders `$cship.git_branch`: the current branch, or the short hash of a
/// detached HEAD.
pub fn render(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    let git_cfg = cfg.git_branch.as_ref();
    if git_cfg.and_then(|g| g.disabled).unwrap_or(false) {
        return None;
    }

    let dir = match ctx
        .workspace
        .as_ref()
        .and_then(|w| w.current_dir.as_deref())
        .or(ctx.cwd.as_deref())
    {
        Some(d) => d,
        None => {
            tracing::warn!("cship.git_branch: workspace.current_dir and cwd absent from context");
            return None;
        }
    };

    let head = match lookup(Path::new(dir)) {
        Lookup::Found(head) => head,
        Lookup::NotRepo => {
            tracing::debug!("cship.git_branch: {dir} is not inside a git repository");
            return None;
        }
        Lookup::Unreadable(reason) => {
            tracing::warn!("cship.git_branch: {reason}");
            return None;
        }
    };

    let symbol = git_cfg
        .and_then(|g| g.symbol.as_deref())
        .unwrap_or(DEFAULT_SYMBOL);
    let style = git_cfg
        .and_then(|g| g.style.as_deref())
        .unwrap_or(DEFAULT_STYLE);
    // Branch names come from a file in the repository, so strip control bytes
    // the same way as the session JSON's strings, before truncating so they do
    // not count toward `truncation_length`.
    let (value, fmt) = match head {
        Head::Branch(name) => {
            let name = crate::ansi::sanitize_control(&name);
            let limit = git_cfg.and_then(|g| g.truncation_length).unwrap_or(0);
            let ellipsis = git_cfg
                .and_then(|g| g.truncation_symbol.as_deref())
                .unwrap_or(DEFAULT_TRUNCATION_SYMBOL);
            let fmt = git_cfg
                .and_then(|g| g.format.as_deref())
                .unwrap_or(DEFAULT_FORMAT);
            (truncate(&name, limit, ellipsis), fmt)
        }
        Head::Detached(sha) => {
            let fmt = git_cfg
                .and_then(|g| g.detached_format.as_deref())
                .unwrap_or(DEFAULT_DETACHED_FORMAT);
            (sha, fmt)
        }
    };
    crate::format::apply_module_format(
        &branch_as_value(fmt),
        Some(&value),
        Some(symbol),
        Some(style),
    )
}

/// The browser build has no filesystem to read.
#[cfg(target_arch = "wasm32")]
fn lookup(_start: &Path) -> Lookup {
    Lookup::NotRepo
}

#[cfg(not(target_arch = "wasm32"))]
fn lookup(start: &Path) -> Lookup {
    // Resolve symlinks and `..` first, so a link into another repository finds
    // that repository's `.git`, as git does.
    let start = std::fs::canonicalize(start).unwrap_or_else(|_| start.to_path_buf());
    let Some(dot_git) = find_dot_git(&start) else {
        return Lookup::NotRepo;
    };
    let head_path = match head_path(&dot_git) {
        Ok(p) => p,
        Err(e) => return Lookup::Unreadable(e),
    };
    let content = match std::fs::read_to_string(&head_path) {
        Ok(c) => c,
        Err(e) => {
            return Lookup::Unreadable(format!("cannot read {}: {e}", head_path.display()));
        }
    };
    match parse_head(&content) {
        // A reftable repository keeps a stub `HEAD` naming this placeholder
        // branch and stores the real one in `reftable/`, which cship does not
        // read.
        Some(Head::Branch(name)) if name == REFTABLE_STUB_BRANCH => Lookup::Unreadable(format!(
            "{} is a reftable repository, which git_branch cannot read; use Starship's $git_branch",
            dot_git.display()
        )),
        Some(head) => Lookup::Found(head),
        None => Lookup::Unreadable(format!(
            "cannot parse {}: {:?}",
            head_path.display(),
            content.trim()
        )),
    }
}

/// The branch a reftable repository's stub `HEAD` points at.
#[cfg(not(target_arch = "wasm32"))]
const REFTABLE_STUB_BRANCH: &str = ".invalid";

/// The first `.git` entry in `start` or one of its parents.
fn find_dot_git(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .map(|dir| dir.join(".git"))
        .find(|candidate| candidate.exists())
}

/// The `HEAD` file for a `.git` directory, or for the git directory a `.git`
/// file names in its `gitdir:` line. A relative `gitdir:` is resolved against
/// the directory holding the `.git` file.
fn head_path(dot_git: &Path) -> Result<PathBuf, String> {
    if dot_git.is_dir() {
        return Ok(dot_git.join("HEAD"));
    }
    let content = match std::fs::read_to_string(dot_git) {
        Ok(c) => c,
        Err(e) => return Err(format!("cannot read {}: {e}", dot_git.display())),
    };
    let gitdir = match content
        .lines()
        .find_map(|line| line.trim().strip_prefix("gitdir:"))
        .map(str::trim)
        .filter(|g| !g.is_empty())
    {
        Some(g) => Path::new(g),
        None => return Err(format!("no gitdir: line in {}", dot_git.display())),
    };
    let base = dot_git.parent().unwrap_or(Path::new(""));
    Ok(base.join(gitdir).join("HEAD"))
}

/// Parses `HEAD`: `ref: refs/heads/<name>` is a branch, a bare hash is a
/// detached HEAD. A ref outside `refs/heads/` is shown without `refs/`.
fn parse_head(content: &str) -> Option<Head> {
    let content = content.trim();
    if let Some(reference) = content.strip_prefix("ref:") {
        let reference = reference.trim();
        let name = reference
            .strip_prefix("refs/heads/")
            .or_else(|| reference.strip_prefix("refs/"))
            .unwrap_or(reference);
        return (!name.is_empty()).then(|| Head::Branch(name.to_string()));
    }
    let is_hash = content.len() >= SHORT_SHA_LEN && content.chars().all(|c| c.is_ascii_hexdigit());
    is_hash.then(|| Head::Detached(content[..SHORT_SHA_LEN].to_string()))
}

/// Cuts `name` to `limit` characters and appends `ellipsis`. A `limit` of 0
/// keeps the whole name.
fn truncate(name: &str, limit: usize, ellipsis: &str) -> String {
    if limit == 0 || name.chars().count() <= limit {
        return name.to_string();
    }
    let kept: String = name.chars().take(limit).collect();
    format!("{kept}{ellipsis}")
}

/// Rewrites `$branch` to `$value`, the variable the shared format parser fills.
/// `$branch_x` and other longer names are left alone.
fn branch_as_value(fmt: &str) -> String {
    let mut out = String::with_capacity(fmt.len());
    let mut rest = fmt;
    while let Some(pos) = rest.find("$branch") {
        let after = &rest[pos + "$branch".len()..];
        let whole_word = !after
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        out.push_str(&rest[..pos]);
        out.push_str(if whole_word { "$value" } else { "$branch" });
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::GitBranchConfig;
    use crate::context::Workspace;

    fn ctx_in(dir: &Path) -> Context {
        Context {
            workspace: Some(Workspace {
                current_dir: Some(dir.to_str().unwrap().to_string()),
                project_dir: None,
            }),
            ..Default::default()
        }
    }

    /// Plain output: no symbol, no style, so assertions see only the value.
    fn plain_cfg() -> CshipConfig {
        CshipConfig {
            git_branch: Some(GitBranchConfig {
                symbol: Some(String::new()),
                style: Some(String::new()),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn repo_with_head(head: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/HEAD"), head).unwrap();
        dir
    }

    #[test]
    fn test_branch_renders_name() {
        let repo = repo_with_head("ref: refs/heads/main\n");
        let out = render(&ctx_in(repo.path()), &plain_cfg());
        assert_eq!(out.as_deref(), Some("main"));
    }

    #[test]
    fn test_branch_with_slash_keeps_full_name() {
        let repo = repo_with_head("ref: refs/heads/feature/x\n");
        let out = render(&ctx_in(repo.path()), &plain_cfg());
        assert_eq!(out.as_deref(), Some("feature/x"));
    }

    #[test]
    fn test_default_symbol_and_style() {
        let repo = repo_with_head("ref: refs/heads/main\n");
        let out = render(&ctx_in(repo.path()), &CshipConfig::default()).unwrap();
        assert_eq!(
            out,
            crate::ansi::apply_style("⎇ main", Some("bold purple")),
            "{out:?}"
        );
    }

    #[test]
    fn test_detached_head_renders_short_sha_through_detached_format() {
        let repo = repo_with_head("0123456789abcdef0123456789abcdef01234567\n");
        let out = render(&ctx_in(repo.path()), &plain_cfg());
        assert_eq!(out.as_deref(), Some("@0123456"));

        let cfg = CshipConfig {
            git_branch: Some(GitBranchConfig {
                symbol: Some("⎇ ".into()),
                style: Some(String::new()),
                detached_format: Some("$symbol($branch)".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let out = render(&ctx_in(repo.path()), &cfg);
        assert_eq!(out.as_deref(), Some("⎇ 0123456"));
    }

    #[test]
    fn test_custom_format_uses_branch_variable() {
        let repo = repo_with_head("ref: refs/heads/dev\n");
        let cfg = CshipConfig {
            git_branch: Some(GitBranchConfig {
                symbol: Some("on ".into()),
                style: Some(String::new()),
                format: Some("$symbol$branch!".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let out = render(&ctx_in(repo.path()), &cfg);
        assert_eq!(out.as_deref(), Some("on dev!"));
    }

    #[test]
    fn test_worktree_gitdir_relative() {
        let root = tempfile::tempdir().unwrap();
        let gitdir = root.path().join("main/.git/worktrees/wt");
        std::fs::create_dir_all(&gitdir).unwrap();
        std::fs::write(gitdir.join("HEAD"), "ref: refs/heads/wt-branch\n").unwrap();
        let wt = root.path().join("wt");
        std::fs::create_dir(&wt).unwrap();
        std::fs::write(wt.join(".git"), "gitdir: ../main/.git/worktrees/wt\n").unwrap();

        let out = render(&ctx_in(&wt), &plain_cfg());
        assert_eq!(out.as_deref(), Some("wt-branch"));
    }

    #[test]
    fn test_worktree_gitdir_absolute() {
        let root = tempfile::tempdir().unwrap();
        let gitdir = root.path().join("main/.git/worktrees/wt");
        std::fs::create_dir_all(&gitdir).unwrap();
        std::fs::write(gitdir.join("HEAD"), "ref: refs/heads/abs-branch\n").unwrap();
        let wt = root.path().join("wt");
        std::fs::create_dir(&wt).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", gitdir.display())).unwrap();

        let out = render(&ctx_in(&wt), &plain_cfg());
        assert_eq!(out.as_deref(), Some("abs-branch"));
    }

    #[test]
    fn test_nested_subdirectory_finds_repo_root() {
        let repo = repo_with_head("ref: refs/heads/main\n");
        let nested = repo.path().join("src/deep/er");
        std::fs::create_dir_all(&nested).unwrap();
        let out = render(&ctx_in(&nested), &plain_cfg());
        assert_eq!(out.as_deref(), Some("main"));
    }

    #[test]
    fn test_falls_back_to_cwd() {
        let repo = repo_with_head("ref: refs/heads/main\n");
        let ctx = Context {
            cwd: Some(repo.path().to_str().unwrap().to_string()),
            ..Default::default()
        };
        assert_eq!(render(&ctx, &plain_cfg()).as_deref(), Some("main"));
    }

    #[test]
    fn test_no_repo_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(lookup(dir.path()), Lookup::NotRepo);
        assert_eq!(render(&ctx_in(dir.path()), &plain_cfg()), None);
    }

    #[test]
    fn test_no_directory_in_context_returns_none() {
        assert_eq!(render(&Context::default(), &plain_cfg()), None);
    }

    #[test]
    fn test_unparseable_head_returns_none() {
        let repo = repo_with_head("garbage\n");
        assert!(matches!(lookup(repo.path()), Lookup::Unreadable(_)));
        assert_eq!(render(&ctx_in(repo.path()), &plain_cfg()), None);
    }

    #[test]
    fn test_git_file_without_gitdir_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".git"), "nothing here\n").unwrap();
        assert!(matches!(lookup(dir.path()), Lookup::Unreadable(_)));
        assert_eq!(render(&ctx_in(dir.path()), &plain_cfg()), None);
    }

    #[test]
    fn test_truncation() {
        let repo = repo_with_head("ref: refs/heads/feature/very-long-name\n");
        let cfg = CshipConfig {
            git_branch: Some(GitBranchConfig {
                symbol: Some(String::new()),
                style: Some(String::new()),
                truncation_length: Some(7),
                ..Default::default()
            }),
            ..Default::default()
        };
        let out = render(&ctx_in(repo.path()), &cfg);
        assert_eq!(out.as_deref(), Some("feature…"));

        let cfg = CshipConfig {
            git_branch: Some(GitBranchConfig {
                symbol: Some(String::new()),
                style: Some(String::new()),
                truncation_length: Some(7),
                truncation_symbol: Some("..".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let out = render(&ctx_in(repo.path()), &cfg);
        assert_eq!(out.as_deref(), Some("feature.."));
    }

    #[test]
    fn test_truncate_counts_characters() {
        assert_eq!(truncate("main", 0, "…"), "main");
        assert_eq!(truncate("main", 4, "…"), "main");
        assert_eq!(truncate("ünïcödé", 3, "…"), "ünï…");
    }

    #[test]
    fn test_disabled_returns_none() {
        let repo = repo_with_head("ref: refs/heads/main\n");
        let cfg = CshipConfig {
            git_branch: Some(GitBranchConfig {
                disabled: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(render(&ctx_in(repo.path()), &cfg), None);
    }

    #[test]
    fn test_control_bytes_in_branch_are_stripped() {
        let repo = repo_with_head("ref: refs/heads/a\x1b[31mb\n");
        let out = render(&ctx_in(repo.path()), &plain_cfg());
        assert_eq!(out.as_deref(), Some("a[31mb"));
    }

    #[test]
    fn test_parse_head() {
        assert_eq!(
            parse_head("ref: refs/heads/main"),
            Some(Head::Branch("main".into()))
        );
        assert_eq!(
            parse_head("ref: refs/remotes/origin/main\n"),
            Some(Head::Branch("remotes/origin/main".into()))
        );
        assert_eq!(parse_head("ref: "), None);
        assert_eq!(parse_head("abc"), None);
        assert_eq!(
            parse_head(&"a".repeat(64)),
            Some(Head::Detached("aaaaaaa".into()))
        );
    }

    #[test]
    fn test_branch_as_value() {
        assert_eq!(
            branch_as_value("[$symbol$branch]($style)"),
            "[$symbol$value]($style)"
        );
        assert_eq!(branch_as_value("$branch_x $branch"), "$branch_x $value");
        assert_eq!(branch_as_value("$value"), "$value");
    }

    #[test]
    fn test_reftable_stub_head_renders_nothing() {
        let repo = repo_with_head("ref: refs/heads/.invalid\n");
        assert_eq!(render(&ctx_in(repo.path()), &plain_cfg()), None);
    }

    #[test]
    fn test_control_bytes_do_not_count_toward_truncation() {
        let repo = repo_with_head("ref: refs/heads/ab\u{7}\u{7}\u{7}cdef\n");
        let cfg = CshipConfig {
            git_branch: Some(GitBranchConfig {
                symbol: Some(String::new()),
                style: Some(String::new()),
                truncation_length: Some(4),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(render(&ctx_in(repo.path()), &cfg).as_deref(), Some("abcd…"));
    }

    #[cfg(unix)]
    #[test]
    fn test_symlink_into_another_repo_uses_that_repo() {
        let outer = repo_with_head("ref: refs/heads/outer\n");
        let inner = repo_with_head("ref: refs/heads/inner\n");
        let link = outer.path().join("link");
        std::os::unix::fs::symlink(inner.path(), &link).unwrap();
        assert_eq!(
            render(&ctx_in(&link), &plain_cfg()).as_deref(),
            Some("inner")
        );
    }
}
