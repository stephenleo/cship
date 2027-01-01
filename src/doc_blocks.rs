//! Test-only helpers for reading the ```` ```toml ```` blocks in the docs.
//!
//! Used by the preset tests, the docs example tests (`src/docs_examples.rs`)
//! and the render check in `tests/docs.rs`, which includes this file with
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
    /// `isCshipConfigFence` in `docs/.vitepress/playground-links.js` applies
    /// the same rule to pick the blocks that get a "Try in playground" link;
    /// change both together.
    pub fn is_cship_config(&self) -> bool {
        match &self.title {
            None => true,
            Some(title) => title.ends_with("cship.toml") || title.ends_with("starship.toml"),
        }
    }
}

/// An opening or closing code fence: up to 3 spaces of indent, then a run of
/// at least three backticks or tildes. Returns (indent, fence char, run
/// length, info string).
fn fence(line: &str) -> Option<(usize, char, usize, &str)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let ch = rest.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let run = rest.len() - rest.trim_start_matches(ch).len();
    if run < 3 {
        return None;
    }
    Some((indent, ch, run, &rest[run..]))
}

/// The VitePress title in a fence's info string (```` ```toml [title] ````).
fn title(info: &str) -> Option<String> {
    let start = info.find('[')?;
    let end = start + info[start..].find(']')?;
    Some(info[start + 1..end].trim().to_string())
}

/// Every ```` ```toml ```` block in `doc`, with its title and line number.
///
/// Follows CommonMark fences: backticks or tildes, up to 3 spaces of indent
/// (stripped from the body), closed by a fence of the same character that is
/// at least as long. The language is matched case-insensitively up to a
/// space, `{` or `:`, so VitePress forms such as ```` ```toml{2} ```` and
/// ```` ```toml:line-numbers ```` count. Panics on an unterminated block, so
/// a broken fence can't hide an example from the checks.
pub fn toml_blocks_with_info(doc: &str) -> Vec<TomlBlock> {
    let doc = lf(doc);
    let mut blocks = Vec::new();
    // The open fence (indent, char, run) and, for a toml fence, its block.
    let mut open: Option<(usize, char, usize, Option<TomlBlock>)> = None;
    for (i, line) in doc.split('\n').enumerate() {
        if let Some((indent, ch, run, block)) = open.as_mut() {
            let closes = fence(line)
                .is_some_and(|(_, c, r, info)| c == *ch && r >= *run && info.trim().is_empty());
            if closes {
                if let Some(block) = block.take() {
                    blocks.push(block);
                }
                open = None;
            } else if let Some(block) = block.as_mut() {
                let strip = line.len() - line.trim_start_matches(' ').len();
                block.body.push_str(&line[strip.min(*indent)..]);
                block.body.push('\n');
            }
            continue;
        }
        let Some((indent, ch, run, info)) = fence(line) else {
            continue;
        };
        if ch == '`' && info.contains('`') {
            continue; // inline code such as ```a``` is not a fence
        }
        let info = info.trim();
        let lang_end = info
            .find(|c: char| c.is_whitespace() || c == '{' || c == ':' || c == '[')
            .unwrap_or(info.len());
        let block = info[..lang_end]
            .eq_ignore_ascii_case("toml")
            .then(|| TomlBlock {
                line: i + 1,
                title: title(&info[lang_end..]),
                body: String::new(),
            });
        open = Some((indent, ch, run, block));
    }
    if let Some((_, _, _, Some(block))) = open {
        panic!("unterminated ```toml block opened at line {}", block.line);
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
