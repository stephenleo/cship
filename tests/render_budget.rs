//! Render-time budget check for the release binary (issue #282).
//!
//! The README promises a render budget of 10 ms. This test spawns the built
//! `cship` binary the way Claude Code does (pipe the session JSON on stdin,
//! read stdout), times each render from spawn to exit, and fails when the
//! median of a case is over the budget. The median is the gate because shared
//! CI runners are noisy; p90, p95 and max are printed for context.
//!
//! It is `#[ignore]`d so a plain `cargo test` (a debug build) skips it. Run it
//! against the optimized binary with:
//!
//! ```text
//! cargo test --release --test render_budget -- --ignored --nocapture
//! ```
//!
//! `usage_limits`, `account` and the Starship / Oh My Posh passthroughs are
//! left out: they depend on the network, the keychain or another program.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The budget the README states, checked against the median.
const BUDGET: Duration = Duration::from_millis(10);
/// Renders timed per case.
const RUNS: usize = 250;
/// Renders run first and left out of the stats (page cache, CPU frequency).
const WARMUP: usize = 20;

/// Every native module that needs no network, keychain or subprocess, one
/// statusline row per group.
const OFFLINE_ROWS: &[&str] = &[
    "$cship.model $cship.model.display_name $cship.model.id $cship.effort $cship.effort.level $cship.cycle_mode $cship.vim $cship.vim.mode $cship.agent $cship.agent.name",
    "$cship.cost $cship.cost.total_cost_usd $cship.cost.total_duration $cship.cost.total_api_duration $cship.cost.total_lines_added $cship.cost.total_lines_removed $cship.peak_usage",
    "$cship.context_bar $cship.context_window.used_percentage $cship.context_window.remaining_percentage $cship.context_window.size $cship.context_window.total_input_tokens $cship.context_window.total_output_tokens $cship.context_window.exceeds_200k $cship.context_window.used_tokens",
    "$cship.context_window.current_usage.input_tokens $cship.context_window.current_usage.output_tokens $cship.context_window.current_usage.cache_creation_input_tokens $cship.context_window.current_usage.cache_read_input_tokens",
    "$cship.cwd $cship.session_id $cship.transcript_path $cship.version $cship.output_style $cship.workspace.current_dir $cship.workspace.project_dir $cship.compactions $cship.compactions.auto $cship.compactions.manual",
];

/// A `cship.toml` whose `lines` are [`OFFLINE_ROWS`] followed by `extra`.
fn config_with(extra: &[&str]) -> String {
    let rows: Vec<String> = OFFLINE_ROWS
        .iter()
        .chain(extra)
        .map(|row| format!("  {row:?},\n"))
        .collect();
    // An all-day peak window, so `$cship.peak_usage` renders the same whatever
    // the time of day and a run that crosses 07:00 or 17:00 Pacific still
    // gives identical output on every render. Peak hours are weekdays only
    // (Pacific) and no config widens that, so the indicator is hidden on
    // weekends and the expect lists below do not check for it.
    format!(
        "[cship]\nlines = [\n{}]\n\n[cship.peak_usage]\nstart_hour = 0\nend_hour = 24\n",
        rows.concat()
    )
}

struct Case {
    name: &'static str,
    config: String,
    stdin: String,
    /// Substrings the rendered stdout must contain, so a broken render cannot
    /// pass as a fast one.
    expect: &'static [&'static str],
}

/// A `compact_boundary` transcript line as Claude Code writes it.
fn compact_boundary_line(uuid: &str, trigger: &str) -> String {
    format!(
        r#"{{"parentUuid":null,"isSidechain":false,"type":"system","subtype":"compact_boundary","content":"Conversation compacted","isMeta":false,"uuid":"{uuid}","level":"info","compactMetadata":{{"trigger":"{trigger}","preTokens":180000}}}}"#
    )
}

/// `tests/fixtures/sample_input_full.json` with `transcript_path` pointed at
/// `transcript` and, when given, the session directories pointed at `dir`.
fn session_json(transcript: &Path, dir: Option<&Path>) -> String {
    let raw = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    let mut json: serde_json::Value = serde_json::from_str(&raw).unwrap();
    json["transcript_path"] = transcript.to_str().unwrap().into();
    if let Some(dir) = dir {
        let d: serde_json::Value = dir.to_str().unwrap().into();
        json["cwd"] = d.clone();
        json["workspace"]["current_dir"] = d.clone();
        json["workspace"]["project_dir"] = d;
    }
    json.to_string()
}

/// A repository in `dir` whose HEAD is `refs/heads/bench-branch`. Uses `git`
/// when it is installed, so the `.git` has its usual contents; otherwise
/// writes `.git/HEAD` by hand, which is all `$cship.git_branch` reads.
fn init_repo(dir: &Path, home: &Path) {
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("HOME", home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    if !(git(&["init", "-q"]) && git(&["symbolic-ref", "HEAD", "refs/heads/bench-branch"])) {
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join(".git/HEAD"), "ref: refs/heads/bench-branch\n").unwrap();
    }
}

/// One render of the release binary, isolated from the developer's config,
/// credentials and caches. Returns the wall time and stdout.
fn render(config: &Path, stdin: &str, isolated: &Path, cwd: &Path) -> (Duration, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cship"));
    cmd.args(["--config", config.to_str().unwrap()])
        .current_dir(cwd)
        .env("HOME", isolated)
        .env("USERPROFILE", isolated)
        .env("CLAUDE_CONFIG_DIR", isolated)
        .env("CLAUDE_HOME", isolated)
        .env("XDG_CONFIG_HOME", isolated.join(".config"))
        .env("XDG_CACHE_HOME", isolated.join(".cache"))
        .env_remove("RUST_LOG")
        .env_remove("CSHIP_ACCOUNT")
        .env_remove("STARSHIP_CONFIG")
        .env_remove("POSH_THEME")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let start = Instant::now();
    let mut child = cmd.spawn().expect("spawn cship");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let elapsed = start.elapsed();
    assert!(out.status.success(), "cship failed: {out:?}");
    (elapsed, String::from_utf8(out.stdout).unwrap())
}

/// Value at quantile `q` of sorted `samples` (nearest rank).
fn quantile(samples: &[Duration], q: f64) -> Duration {
    let rank = ((q * samples.len() as f64).ceil() as usize).clamp(1, samples.len());
    samples[rank - 1]
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

#[test]
#[ignore = "timing check: run with `cargo test --release --test render_budget -- --ignored --nocapture`"]
fn release_binary_renders_within_budget() {
    if cfg!(debug_assertions) {
        println!("note: this is a debug build; run with --release to measure the shipped binary");
    }

    let root = tempfile::tempdir().unwrap();
    let isolated = root.path().join("home");
    std::fs::create_dir_all(&isolated).unwrap();
    let transcript = root.path().join("session.jsonl");
    std::fs::write(
        &transcript,
        format!(
            "{}\n{}\n",
            compact_boundary_line("a", "auto"),
            compact_boundary_line("b", "manual")
        ),
    )
    .unwrap();
    let repo = root.path().join("repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    init_repo(&repo, &isolated);

    let cases = [
        Case {
            name: "offline modules",
            config: config_with(&[]),
            stdin: session_json(&transcript, None),
            expect: &[
                "Opus",
                "security-reviewer",
                // Compactions read the transcript.
                "↻ 2",
                "$0.01",
                "15234",
                "test-session-id",
            ],
        },
        Case {
            name: "offline modules + git_branch",
            config: config_with(&["$cship.git_branch"]),
            stdin: session_json(&transcript, Some(&repo.join("src"))),
            expect: &["Opus", "security-reviewer", "↻ 2", "bench-branch"],
        },
    ];

    let mut over_budget = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let config = root.path().join(format!("cship-{i}.toml"));
        std::fs::write(&config, &case.config).unwrap();

        let (_, first) = render(&config, &case.stdin, &isolated, &repo);
        for needle in case.expect {
            assert!(
                first.contains(needle),
                "{}: render is missing {needle:?}:\n{first}",
                case.name
            );
        }
        for _ in 1..WARMUP {
            render(&config, &case.stdin, &isolated, &repo);
        }

        let mut samples: Vec<Duration> = (0..RUNS)
            .map(|_| {
                let (t, out) = render(&config, &case.stdin, &isolated, &repo);
                assert_eq!(out, first, "{}: output changed between renders", case.name);
                t
            })
            .collect();
        samples.sort();
        let median = quantile(&samples, 0.5);
        println!(
            "{:<30} runs={RUNS} median={:.2}ms p90={:.2}ms p95={:.2}ms max={:.2}ms",
            case.name,
            ms(median),
            ms(quantile(&samples, 0.9)),
            ms(quantile(&samples, 0.95)),
            ms(samples[samples.len() - 1]),
        );
        if median > BUDGET {
            over_budget.push(format!("{} median {:.2}ms", case.name, ms(median)));
        }
    }

    assert!(
        over_budget.is_empty(),
        "render budget of {}ms exceeded: {}",
        BUDGET.as_millis(),
        over_budget.join(", ")
    );
}
