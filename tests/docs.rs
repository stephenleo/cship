//! Docs examples and the playground render entry point.

mod common;
#[allow(dead_code)]
#[path = "../src/doc_blocks.rs"]
mod doc_blocks;
use common::{cship, isolated_config_dir};

// ── #242: complete docs examples render end to end ───────────────────────

/// README.md and every docs page: the per-key and per-token checks for all
/// docs blocks live in `src/docs_examples.rs`.
fn docs_pages() -> Vec<std::path::PathBuf> {
    let mut pages = vec![std::path::PathBuf::from("README.md")];
    for entry in std::fs::read_dir("docs").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "md") {
            pages.push(path);
        }
    }
    pages.sort();
    pages
}

/// Runs the binary on every complete docs example (`[cship] lines = ...`)
/// and fails on a token the renderer doesn't know, which renders as nothing
/// with an "unknown native module" warning on stderr.
#[test]
fn test_complete_docs_examples_render_every_token() {
    let json = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("cship.toml");
    let mut rendered = 0;
    for page in docs_pages() {
        let file = page.display().to_string();
        let text = std::fs::read_to_string(&page).unwrap();
        for (i, block) in doc_blocks::toml_blocks_with_info(&text)
            .into_iter()
            .enumerate()
        {
            let mut doc: toml::Value = match toml::from_str(&block.body) {
                Ok(doc) => doc,
                Err(e) => panic!("{file} block {}: not valid TOML: {e}", i + 1),
            };
            let has_lines = doc.get("cship").and_then(|c| c.get("lines")).is_some();
            if !block.is_cship_config() || !has_lines {
                continue;
            }
            // Keep usage_limits on stdin so no example reaches the usage API
            // with a developer's real OAuth token.
            let cship_table = doc["cship"].as_table_mut().unwrap();
            let limits = cship_table
                .entry("usage_limits")
                .or_insert_with(|| toml::Value::Table(Default::default()));
            limits
                .as_table_mut()
                .unwrap()
                .insert("stdin_only".into(), toml::Value::Boolean(true));
            let label = format!("{file} block {} (line {})", i + 1, block.line);
            std::fs::write(&config, toml::to_string(&doc).unwrap()).unwrap();
            let output = cship()
                .env("RUST_LOG", "warn")
                .arg("--config")
                .arg(&config)
                .write_stdin(json.clone())
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{label}: exit {:?}", output.status);
            assert!(!stdout.trim().is_empty(), "{label}: rendered nothing");
            assert!(
                !stderr.contains("unknown native module"),
                "{label}: unknown token: {stderr}"
            );
            rendered += 1;
        }
    }
    assert!(rendered >= 15, "only {rendered} complete examples found");
}

/// The playground's shared entry point (`cship::playground::render`, which the
/// wasm build on cship.dev calls) prints what the binary prints for the same
/// config and session JSON. The presets used here have no Starship
/// passthrough, `$fill` or clock-dependent module, so the output is stable.
#[test]
fn test_playground_render_matches_binary() {
    let stdin = std::fs::read_to_string("tests/fixtures/sample_input_full.json").unwrap();
    for preset in ["material-hex", "minimal"] {
        let path = format!("presets/{preset}.toml");
        let toml = std::fs::read_to_string(&path).unwrap();
        let isolated = isolated_config_dir();
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_cship"))
            .args(["--config", &path])
            .env("CLAUDE_CONFIG_DIR", &isolated)
            .env("CLAUDE_HOME", &isolated)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                child.stdin.take().unwrap().write_all(stdin.as_bytes())?;
                child.wait_with_output()
            })
            .unwrap();
        assert!(output.status.success(), "{preset}: cship exited non-zero");
        let printed = String::from_utf8(output.stdout).unwrap();

        let rendered = cship::playground::render(&stdin, &toml, None).unwrap();
        assert!(!rendered.is_empty(), "{preset}: empty render");
        assert_eq!(rendered + "\n", printed, "{preset}");
    }
}
