//! Codex: the `codex-mcp` server and `cship setup` for Codex.

mod common;
use common::cship;

#[test]
fn test_codex_mcp_handshake_and_read_render_ui_tree() {
    let snapshot = std::fs::read_to_string("tests/fixtures/codex_snapshot_full.json").unwrap();
    let snapshot: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
    let read = serde_json::json!({
        "jsonrpc": "2.0", "id": 3, "method": "resources/read",
        "params": {
            "uri": "ui://cship/footer",
            "_meta": {"com.openai/codex-statusline-state": snapshot},
        },
    });
    let input = format!(
        "{}\n{}\n{}\n{}\n",
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        read,
    );

    let output = cship()
        .args(["--config", "tests/fixtures/codex_basic.toml", "codex-mcp"])
        .write_stdin(input)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let replies: Vec<serde_json::Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(replies.len(), 3, "notification must not get a reply");
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "cship");
    assert_eq!(
        replies[1]["result"]["tools"][0]["_meta"]["openai/ui"]["entrypoints"][0]["type"],
        "statusline"
    );

    let tree: serde_json::Value = serde_json::from_str(
        replies[2]["result"]["contents"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(tree["type"], "text", "root is one inline text element");
    assert!(!tree.to_string().contains("\"row\""));
    let model = &tree["children"][0];
    assert_eq!(model["props"]["color"], "green");
    assert!(
        model["children"][0]
            .as_str()
            .unwrap()
            .contains("gpt-5.5-codex")
    );
    let rendered = tree.to_string();
    assert!(!rendered.contains('\u{1b}'), "no ANSI escapes in UI tree");
    // `$fill` renders as one space, followed by the context percentage.
    assert_eq!(
        tree["children"][1], " 25",
        "context percentage rendered after the fill: {rendered}"
    );
}

#[test]
fn test_codex_setup_warns_about_disabled_feature_flag() {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config.toml");
    std::fs::write(&config, "[features]\ntui_extensions_statusline = false\n").unwrap();

    let output = cship()
        .args(["codex-setup", "--codex-home"])
        .arg(home.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("+ mcp_servers.cship"), "{stdout}");
    assert!(stdout.contains("+ tui.status_line_provider"), "{stdout}");
    assert!(
        stdout.contains(
            "! Codex: features.tui_extensions_statusline is set but not true, which turns custom status lines off on every Codex release; set it to true"
        ),
        "{stdout}"
    );
    assert!(!stdout.contains("/experimental"), "{stdout}");
    let written = std::fs::read_to_string(&config).unwrap();
    assert!(
        written.contains("tui_extensions_statusline = false"),
        "the user's value is kept: {written}"
    );
}
