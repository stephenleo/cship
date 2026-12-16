//! Test-only helpers for reading the ```` ```toml ```` blocks in the docs.
//!
//! Used by the preset tests, the docs example tests (`src/docs_examples.rs`)
//! and the render check in `tests/cli.rs`, which includes this file with
//! `#[path]`. Keep it free of `crate::` paths so that include keeps working.

/// `text` with CRLF line endings turned into LF. Git on Windows checks
/// files out with CRLF, so docs and presets may use either.
pub fn lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// One ```` ```toml ```` block of a Markdown file.
pub struct TomlBlock {
    /// 1-based line number of the opening fence.
    pub line: usize,
    /// The VitePress title from the info string (```` ```toml [title] ````), if any.
    pub title: Option<String>,
    /// The block's contents, with LF line endings.
    pub body: String,
}

impl TomlBlock {
    /// Whether the block is a cship config file. A block titled with another
    /// file name (such as ```` ```toml [~/.codex/config.toml] ````) is not.
    pub fn is_cship_config(&self) -> bool {
        match &self.title {
            None => true,
            Some(title) => title.ends_with("cship.toml") || title.ends_with("starship.toml"),
        }
    }
}

/// Every ```` ```toml ```` block in `doc`, with its title and line number.
/// Fences must start a line, as they do in the docs.
pub fn toml_blocks_with_info(doc: &str) -> Vec<TomlBlock> {
    let doc = lf(doc);
    let mut blocks = Vec::new();
    let mut open: Option<TomlBlock> = None;
    for (i, line) in doc.split('\n').enumerate() {
        if let Some(block) = open.as_mut() {
            if line.starts_with("```") {
                blocks.extend(open.take());
            } else {
                block.body.push_str(line);
                block.body.push('\n');
            }
            continue;
        }
        let Some(info) = line.strip_prefix("```toml") else {
            continue;
        };
        if !(info.is_empty() || info.starts_with(' ')) {
            continue;
        }
        let title = info
            .trim()
            .strip_prefix('[')
            .and_then(|t| t.strip_suffix(']'))
            .map(str::to_string);
        open = Some(TomlBlock {
            line: i + 1,
            title,
            body: String::new(),
        });
    }
    blocks
}

/// The contents of every ```` ```toml ```` block in `doc`, with LF line endings.
pub fn toml_blocks(doc: &str) -> Vec<String> {
    toml_blocks_with_info(doc)
        .into_iter()
        .map(|b| b.body)
        .collect()
}
