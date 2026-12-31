//! `cship share`: print a playground link with the active config loaded.
//!
//! The config travels in the URL fragment, which browsers do not send to the
//! server. Nothing here uses the network or writes a file.

use std::io::Write;
use std::path::Path;

use crate::config::{ConfigSource, CshipConfig};

const PLAYGROUND: &str = "https://cship.dev/playground#config=";

/// Native modules the playground can't render. Mirrors `NO_BROWSER_OUTPUT` in
/// `docs/.vitepress/playground-links.js`; a unit test keeps the two in step.
const NO_BROWSER_OUTPUT: &[&str] = &["cship.account", "cship.compactions", "cship.git_branch"];

/// What `cship share` prints for one config file.
#[derive(Debug)]
struct Share {
    url: String,
    /// The layout's `$` tokens that stay empty in the browser.
    unsupported: Vec<String>,
}

/// Run the subcommand: find the config from the current directory, falling back
/// to the global one, and print its link. Returns the process exit code.
pub fn run(config_override: Option<&Path>) -> i32 {
    let cwd = std::env::current_dir().ok();
    let source =
        crate::config::load_with_source(config_override, cwd.as_deref().and_then(Path::to_str))
            .source;
    let result = match source {
        ConfigSource::DedicatedFile(path) => share(&path, true),
        ConfigSource::ProjectLocal(path)
        | ConfigSource::Global(path)
        | ConfigSource::Override(path) => share(&path, false),
        ConfigSource::Default => Err(anyhow::anyhow!(
            "no config file found; run `cship preset default -o ~/.config/cship.toml` to create one"
        )),
    };
    match result {
        Ok(share) => {
            println!("{}", share.url);
            if !share.unsupported.is_empty() {
                // stderr, so that piping the link into a clipboard tool copies
                // only the link. A closed stderr is not worth failing over.
                let _ = writeln!(
                    std::io::stderr(),
                    "note: the playground can't render {}, so they stay empty there",
                    share.unsupported.join(", ")
                );
            }
            0
        }
        Err(e) => {
            tracing::error!("cship share: {e}");
            1
        }
    }
}

/// Read the config at `path` and build its link. `dedicated` is true for a
/// `cship.toml`, which may also use the legacy format without a `[cship]` table.
fn share(path: &Path, dedicated: bool) -> anyhow::Result<Share> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("cannot read config file {}: {e}", path.display()))?;
    // The same link from a CRLF checkout (Git on Windows) as from an LF one.
    let raw = raw.replace("\r\n", "\n");
    let parsed = if dedicated {
        crate::config::parse_cship_toml(&raw)
    } else {
        crate::config::parse_starship_toml(&raw)
    };
    let cfg = parsed.map_err(|e| anyhow::anyhow!("malformed TOML in {}: {e}", path.display()))?;
    let Some(config) = cship_tables(&raw, dedicated)? else {
        anyhow::bail!("{} has no [cship] section to share", path.display());
    };
    Ok(Share {
        url: format!("{PLAYGROUND}{}", base64url(config.as_bytes())),
        unsupported: unsupported_tokens(&cfg),
    })
}

/// The part of a config file that the playground renders: `[cship]` and the
/// `[cship.*]` tables, as written. A `cship.toml` without them is in the legacy
/// format, where the whole file is cship's. `None` when there is nothing to keep.
fn cship_tables(raw: &str, dedicated: bool) -> anyhow::Result<Option<String>> {
    let mut doc: toml_edit::DocumentMut = raw.parse()?;
    if !doc.contains_key("cship") {
        return Ok(dedicated.then(|| raw.to_string()));
    }
    let others: Vec<String> = doc
        .iter()
        .map(|(key, _)| key.to_string())
        .filter(|key| key != "cship")
        .collect();
    if others.is_empty() {
        return Ok(Some(raw.to_string()));
    }
    for key in &others {
        doc.remove(key);
    }
    // Comments after the last table may belong to a dropped one.
    doc.set_trailing("");
    if let Some((key, item)) = doc.as_table_mut().get_key_value_mut("cship") {
        drop_detached_key_comments(key, item);
        if let Some(table) = item.as_table_mut() {
            drop_detached_comments(table);
        }
    }
    Ok(Some(format!("{}\n", doc.to_string().trim())))
}

/// A table header's leading comments include any left at the end of the table
/// before it, which may have been dropped.
fn drop_detached_comments(table: &mut toml_edit::Table) {
    keep_attached_comment(table.decor_mut());
    for (_, item) in table.iter_mut() {
        if let Some(child) = item.as_table_mut() {
            drop_detached_comments(child);
        }
    }
}

/// The same for a `cship` written without a header, as `cship = { … }` or as
/// dotted keys (`cship.lines = …`), where the comments are in front of a key.
fn drop_detached_key_comments(mut key: toml_edit::KeyMut, item: &mut toml_edit::Item) {
    match item.as_table_mut() {
        Some(table) if table.is_dotted() => {
            for (key, item) in table.iter_mut() {
                drop_detached_key_comments(key, item);
            }
        }
        _ => keep_attached_comment(key.leaf_decor_mut()),
    }
}

/// Keep only the comment block directly above, the one with no blank line in
/// between.
fn keep_attached_comment(decor: &mut toml_edit::Decor) {
    let Some(prefix) = decor.prefix().and_then(|p| p.as_str()) else {
        return;
    };
    let lines: Vec<&str> = prefix.split_inclusive('\n').collect();
    // The last piece has no newline when it is the indentation of what follows.
    let blank = |line: &&str| line.ends_with('\n') && line.trim().is_empty();
    if let Some(blank) = lines.iter().rposition(blank) {
        let attached = format!("\n{}", lines[blank + 1..].concat());
        decor.set_prefix(attached);
    }
}

/// The layout's tokens that render nothing in the browser: Starship and Oh My
/// Posh passthrough, and the modules in [`NO_BROWSER_OUTPUT`].
fn unsupported_tokens(cfg: &CshipConfig) -> Vec<String> {
    let mut unsupported: Vec<String> = Vec::new();
    for name in crate::renderer::layout_token_names(cfg) {
        let renders = name.starts_with("cship.")
            && !NO_BROWSER_OUTPUT.iter().any(|module| {
                name.strip_prefix(module)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            });
        let token = format!("${name}");
        if !renders && !unsupported.contains(&token) {
            unsupported.push(token);
        }
    }
    unsupported
}

/// URL-safe base64 without padding (RFC 4648 section 5), which the playground
/// decodes with `docs/.vitepress/theme/playground/base64url.js`.
fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut group = [0u8; 3];
        group[..chunk.len()].copy_from_slice(chunk);
        let bits = u32::from_be_bytes([0, group[0], group[1], group[2]]);
        // 1, 2 or 3 input bytes give 2, 3 or 4 characters.
        for i in 0..=chunk.len() {
            out.push(char::from(ALPHABET[(bits >> (18 - 6 * i)) as usize & 63]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const STARSHIP: &str = include_str!("../tests/fixtures/share_starship.toml");
    const FILTERED: &str = include_str!("../tests/fixtures/share_filtered.toml");
    const URL: &str = include_str!("../tests/fixtures/share_url.txt");

    fn lf(text: &str) -> String {
        text.replace("\r\n", "\n")
    }

    fn filtered(raw: &str, dedicated: bool) -> Option<String> {
        cship_tables(raw, dedicated).unwrap()
    }

    #[test]
    fn test_only_cship_tables_are_kept() {
        assert_eq!(filtered(&lf(STARSHIP), false), Some(lf(FILTERED)));
    }

    #[test]
    fn test_comments_of_dropped_tables_are_not_shared() {
        let raw = "[env_var]\nx = 1\n# token = \"secret\"\n\n[cship.model]\nstyle = \"bold\"\n\n\
                   # host = \"secret\"\n\n# Cost\n[cship.cost]\n\n[aws]\n# key = \"secret\"\n";
        assert_eq!(
            filtered(raw, false).unwrap(),
            "[cship.model]\nstyle = \"bold\"\n\n# Cost\n[cship.cost]\n"
        );
    }

    /// Without a `[cship]` header, the comments are in front of a key.
    #[test]
    fn test_comments_of_dropped_keys_are_not_shared() {
        let raw = "add_newline = false\n# token = \"secret\"\n\n# Layout\ncship.lines = []\n\
                   # host = \"secret\"\n\n  # Model\n  cship.model.style = \"bold\"\n";
        assert_eq!(
            filtered(raw, false).unwrap(),
            "# Layout\ncship.lines = []\n\n  # Model\n  cship.model.style = \"bold\"\n"
        );

        let raw = "add_newline = false\n# token = \"secret\"\n\n# Mine\ncship = { lines = [] }\n";
        assert_eq!(
            filtered(raw, false).unwrap(),
            "# Mine\ncship = { lines = [] }\n"
        );
    }

    #[test]
    fn test_a_file_with_only_cship_tables_is_kept_as_written() {
        let raw = "# Mine\n\n[cship]\nlines = []\n# trailing\n";
        assert_eq!(filtered(raw, true).unwrap(), raw);
    }

    #[test]
    fn test_a_config_without_a_cship_table() {
        let legacy = "lines = [\"$cship.model\"]\n\n[model]\nstyle = \"bold\"\n";
        assert_eq!(filtered(legacy, true).unwrap(), legacy);
        assert_eq!(filtered("[directory]\nstyle = \"bold\"\n", false), None);
    }

    #[test]
    fn test_base64url_matches_rfc_4648_without_padding() {
        for (input, encoded) in [
            ("", ""),
            ("f", "Zg"),
            ("fo", "Zm8"),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
            // `+` and `/` in standard base64.
            ("?>>", "Pz4-"),
            ("???", "Pz8_"),
        ] {
            assert_eq!(base64url(input.as_bytes()), encoded, "{input}");
        }
    }

    /// The docs tests decode the same fixture with the playground's decoder.
    #[test]
    fn test_the_shared_link_decodes_to_the_filtered_config() {
        let fragment = URL.trim_end().strip_prefix(PLAYGROUND).unwrap();
        let (mut bytes, mut bits, mut len) = (Vec::new(), 0u32, 0);
        for c in fragment.chars() {
            let value = match c {
                'A'..='Z' => c as u32 - 'A' as u32,
                'a'..='z' => c as u32 - 'a' as u32 + 26,
                '0'..='9' => c as u32 - '0' as u32 + 52,
                '-' => 62,
                '_' => 63,
                _ => panic!("{c:?} is not base64url"),
            };
            bits = (bits << 6 | value) & 0xffff;
            len += 6;
            if len >= 8 {
                len -= 8;
                bytes.push((bits >> len) as u8);
            }
        }
        assert_eq!(String::from_utf8(bytes).unwrap(), lf(FILTERED));
    }

    #[test]
    fn test_unsupported_tokens_follow_the_layout() {
        let cfg = CshipConfig {
            lines: Some(vec![
                "$cship.model $cship.account$fill$cship.compactions.auto".into(),
                "$starship_prompt $omp_prompt [$literal](bold) $cship.account".into(),
            ]),
            ..Default::default()
        };
        assert_eq!(
            unsupported_tokens(&cfg),
            [
                "$cship.account",
                "$cship.compactions.auto",
                "$starship_prompt",
                "$omp_prompt"
            ]
        );

        // `format` takes priority over `lines`, as it does when rendering.
        let cfg = CshipConfig {
            format: Some("$cship.model$line_break$git_status".into()),
            lines: Some(vec!["$directory".into()]),
            ..Default::default()
        };
        assert_eq!(unsupported_tokens(&cfg), ["$git_status"]);
    }

    #[test]
    fn test_unsupported_modules_match_the_docs_list() {
        let js = include_str!("../docs/.vitepress/playground-links.js");
        let list = js
            .split_once("const NO_BROWSER_OUTPUT = [")
            .and_then(|(_, rest)| rest.split_once(']'))
            .expect("NO_BROWSER_OUTPUT in playground-links.js")
            .0;
        let in_docs: Vec<&str> = list
            .split(',')
            .map(|s| s.trim().trim_matches('\''))
            .collect();
        assert_eq!(in_docs, NO_BROWSER_OUTPUT);
    }
}
