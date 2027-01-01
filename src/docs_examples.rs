//! Checks every ```` ```toml ```` example in the docs against the config
//! structs, the published JSON schema and the renderer's token names.
//!
//! The config structs have no `deny_unknown_fields`, so a stale or misspelled
//! key in an example is silently ignored at runtime. These tests catch it.
//!
//! A block that is not a cship config (such as Codex's own config file) is
//! skipped only when its fence names another file as its VitePress title:
//! ```` ```toml [~/.codex/config.toml] ````. Every other block must have a
//! `cship` table (or only the top-level `"$schema"` key).
//!
//! `tests/docs.rs` renders the complete examples (those with `[cship] lines`)
//! through the built binary.

use crate::config::{CshipConfig, parse_cship_toml, schema_json};
use crate::doc_blocks::{TomlBlock, toml_blocks_with_info};
use serde_json::Value as Json;

/// Every Markdown file whose TOML blocks are checked.
const DOCS: &[(&str, &str)] = &[
    ("README.md", include_str!("../README.md")),
    (
        "docs/antigravity.md",
        include_str!("../docs/antigravity.md"),
    ),
    ("docs/codex.md", include_str!("../docs/codex.md")),
    (
        "docs/configuration.md",
        include_str!("../docs/configuration.md"),
    ),
    (
        "docs/contributing.md",
        include_str!("../docs/contributing.md"),
    ),
    ("docs/faq.md", include_str!("../docs/faq.md")),
    ("docs/index.md", include_str!("../docs/index.md")),
    (
        "docs/passthrough.md",
        include_str!("../docs/passthrough.md"),
    ),
    ("docs/showcase.md", include_str!("../docs/showcase.md")),
];

/// The `#[serde(alias = ...)]` keys in `src/config.rs`, with the field each
/// one stands for. The docs say either spelling works, so examples may use
/// both. `serde_aliases_match_config_rs` keeps this list complete.
pub(crate) const SERDE_ALIASES: &[(&str, &str)] = &[
    ("total_duration", "total_duration_ms"),
    ("total_api_duration", "total_api_duration_ms"),
];

/// Where a block came from, for failure messages.
struct Located<'a> {
    file: &'a str,
    /// 1-based position among the file's TOML blocks.
    index: usize,
    block: TomlBlock,
}

impl Located<'_> {
    fn label(&self) -> String {
        format!(
            "{} block {} (line {})",
            self.file, self.index, self.block.line
        )
    }
}

/// The cship config blocks of `docs`: every TOML block not titled with another file name.
fn cship_blocks<'a>(docs: &[(&'a str, &str)]) -> Vec<Located<'a>> {
    docs.iter()
        .flat_map(|(file, text)| {
            toml_blocks_with_info(text)
                .into_iter()
                .enumerate()
                .filter(|(_, block)| block.is_cship_config())
                .map(|(i, block)| Located {
                    file,
                    index: i + 1,
                    block,
                })
        })
        .collect()
}

/// The published JSON schema, walked key by key.
struct Schema {
    root: Json,
}

impl Schema {
    fn new() -> Self {
        Schema {
            root: serde_json::from_str(&schema_json()).expect("schema is JSON"),
        }
    }

    /// The object schemas `schema` allows: `$ref`s followed and `anyOf`
    /// alternatives flattened, with the `null` alternative of an `Option` dropped.
    fn alternatives<'a>(&'a self, schema: &'a Json) -> Vec<&'a Json> {
        if let Some(target) = schema.get("$ref").and_then(Json::as_str) {
            let pointer = target.strip_prefix('#').unwrap_or(target);
            let resolved = self
                .root
                .pointer(pointer)
                .unwrap_or_else(|| panic!("schema $ref {target} does not resolve"));
            return self.alternatives(resolved);
        }
        if let Some(any_of) = schema.get("anyOf").and_then(Json::as_array) {
            return any_of.iter().flat_map(|s| self.alternatives(s)).collect();
        }
        if schema.get("type").and_then(Json::as_str) == Some("null") {
            return Vec::new();
        }
        vec![schema]
    }

    /// The schema for `key` in a table described by `schema`: a named property,
    /// or `additionalProperties` for a free-form map such as `labels`.
    /// `Some(None)` means any value is allowed (`additionalProperties: true`).
    fn property<'a>(&'a self, schema: &'a Json, key: &str) -> Option<Option<&'a Json>> {
        // schemars leaves serde aliases out of `properties`; look them up by
        // their canonical name.
        let canonical = SERDE_ALIASES
            .iter()
            .find(|(alias, _)| *alias == key)
            .map_or(key, |(_, name)| *name);
        self.alternatives(schema).into_iter().find_map(|alt| {
            let props = alt.get("properties");
            if let Some(prop) = props.and_then(|p| p.get(key).or_else(|| p.get(canonical))) {
                return Some(Some(prop));
            }
            match alt.get("additionalProperties") {
                Some(Json::Bool(true)) => Some(None),
                Some(extra @ Json::Object(_)) => Some(Some(extra)),
                _ => None,
            }
        })
    }

    /// Push the path of every key in `value` the schema does not know.
    fn check(&self, schema: &Json, value: &toml::Value, path: &str, unknown: &mut Vec<String>) {
        match value {
            toml::Value::Table(table) => {
                for (key, child) in table {
                    let child_path = format!("{path}.{key}");
                    match self.property(schema, key) {
                        None => unknown.push(child_path),
                        Some(None) => {}
                        Some(Some(child_schema)) => {
                            self.check(child_schema, child, &child_path, unknown)
                        }
                    }
                }
            }
            toml::Value::Array(items) => {
                let item_schema = self
                    .alternatives(schema)
                    .into_iter()
                    .find_map(|alt| alt.get("items"));
                if let Some(item_schema) = item_schema {
                    for (i, item) in items.iter().enumerate() {
                        self.check(item_schema, item, &format!("{path}[{i}]"), unknown);
                    }
                }
            }
            // Scalar types are checked by deserializing into `CshipConfig`.
            _ => {}
        }
    }

    /// The unknown key paths under `cship` in `doc`. Other top-level tables
    /// are Starship's own config (passthrough modules) and are not checked.
    fn unknown_keys(&self, doc: &toml::Value) -> Vec<String> {
        let mut unknown = Vec::new();
        if let Some(cship) = doc.get("cship") {
            let schema = &self.root["properties"]["cship"];
            self.check(schema, cship, "cship", &mut unknown);
        }
        unknown
    }
}

/// Whether the renderer resolves the `$cship.<name>` token `name` (without `$`).
fn is_known_token(name: &str) -> bool {
    if crate::modules::ALL_NATIVE_MODULES.contains(&name) {
        return true;
    }
    // Model-scoped weekly limits are keyed by the usage API, not by cship.
    matches!(
        name.strip_prefix("cship.usage_limits.model."),
        Some(key) if !key.is_empty()
    )
}

/// Every string in `value`, with its key path.
fn strings<'a>(value: &'a toml::Value, path: String, out: &mut Vec<(String, &'a str)>) {
    match value {
        toml::Value::String(s) => out.push((path, s)),
        toml::Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                strings(item, format!("{path}[{i}]"), out);
            }
        }
        toml::Value::Table(table) => {
            for (key, child) in table {
                strings(child, format!("{path}.{key}"), out);
            }
        }
        _ => {}
    }
}

/// The `$cship.*` tokens in `doc` that no module renders, as `path: $token`.
fn unknown_tokens(doc: &toml::Value) -> Vec<String> {
    let Some(cship) = doc.get("cship") else {
        return Vec::new();
    };
    let mut all = Vec::new();
    strings(cship, "cship".to_string(), &mut all);
    let mut unknown = Vec::new();
    for (path, s) in all {
        // The top-level `format` is split on `$line_break` before tokenizing.
        for line in s.split("$line_break") {
            for name in crate::renderer::native_token_names(line) {
                if !is_known_token(&name) {
                    unknown.push(format!("{path}: ${name}"));
                }
            }
        }
    }
    unknown
}

/// Every problem with one block, empty when it is a valid cship example.
fn problems(schema: &Schema, block: &str) -> Vec<String> {
    let doc: toml::Value = match toml::from_str(block) {
        Ok(doc) => doc,
        Err(e) => return vec![format!("not valid TOML: {e}")],
    };
    if doc.get("cship").is_none() && doc.get("$schema").is_none() {
        return vec![
            "no [cship] table; if this is another program's config, title the fence \
             with its file name, e.g. ```toml [~/.codex/config.toml]"
                .to_string(),
        ];
    }
    let mut out = Vec::new();
    let parsed: Result<CshipConfig, _> = parse_cship_toml(block);
    if let Err(e) = parsed {
        out.push(format!("does not deserialize into CshipConfig: {e}"));
    }
    out.extend(
        schema
            .unknown_keys(&doc)
            .into_iter()
            .map(|k| format!("unknown key {k}")),
    );
    out.extend(
        unknown_tokens(&doc)
            .into_iter()
            .map(|t| format!("unknown token {t}")),
    );
    out
}

#[test]
fn every_docs_toml_example_is_valid_cship_config() {
    let schema = Schema::new();
    let blocks = cship_blocks(DOCS);
    assert!(blocks.len() > 40, "found only {} blocks", blocks.len());
    let failures: Vec<String> = blocks
        .iter()
        .flat_map(|b| {
            problems(&schema, &b.block.body)
                .into_iter()
                .map(|p| format!("{}: {p}", b.label()))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// A new docs page with TOML examples must be added to `DOCS`.
#[test]
fn every_docs_page_with_toml_is_checked() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs");
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let name = format!("docs/{}", path.file_name().unwrap().to_string_lossy());
        if !toml_blocks_with_info(&text).is_empty() {
            assert!(
                DOCS.iter().any(|(file, _)| *file == name),
                "{name} has TOML blocks but is not in DOCS"
            );
        }
    }
}

#[test]
fn serde_aliases_match_config_rs() {
    let config = include_str!("config.rs");
    let found: Vec<&str> = config
        .split("#[serde(alias = \"")
        .skip(1)
        .map(|rest| &rest[..rest.find('"').unwrap()])
        .collect();
    let listed: Vec<&str> = SERDE_ALIASES.iter().map(|(alias, _)| *alias).collect();
    assert_eq!(found, listed, "update SERDE_ALIASES to match src/config.rs");
}

#[test]
fn checker_accepts_serde_aliases() {
    let schema = Schema::new();
    let block = "[cship.cost.total_duration]\nstyle = \"dim\"\n\n\
                 [cship.cost.total_api_duration]\nstyle = \"dim\"\n";
    assert!(problems(&schema, block).is_empty());
}

#[test]
fn toml_fences_follow_commonmark() {
    let doc = "```toml{2}\na = 1\n```\n\
               ```TOML:line-numbers [cship.toml]\nb = 2\n```\n\
               ~~~toml\nc = 3\n~~~\n\
               1. Step\n   ```toml\n   d = 4\n   ```\n\
               ````md\n```toml\nnot = \"a block\"\n```\n````\n\
               ```tomlx\ne = 5\n```\n";
    let blocks = toml_blocks_with_info(doc);
    let bodies: Vec<&str> = blocks.iter().map(|b| b.body.as_str()).collect();
    assert_eq!(bodies, ["a = 1\n", "b = 2\n", "c = 3\n", "d = 4\n"]);
    assert_eq!(blocks[1].title.as_deref(), Some("cship.toml"));
    assert_eq!(blocks[3].line, 11);
}

#[test]
#[should_panic(expected = "unterminated")]
fn unterminated_toml_fence_panics() {
    toml_blocks_with_info("text\n```toml\na = 1\n");
}

#[test]
fn codex_config_blocks_are_skipped_by_their_title() {
    let blocks = toml_blocks_with_info(include_str!("../docs/codex.md"));
    assert!(!blocks.is_empty());
    for block in &blocks {
        assert_eq!(block.title.as_deref(), Some("~/.codex/config.toml"));
        assert!(!block.is_cship_config());
    }
}

#[test]
fn checker_reports_unknown_keys_with_their_path() {
    let schema = Schema::new();
    let block = "[cship]\nlines = []\n\n[cship.model]\nsymbl = \"x\"\n\n[cship.nope]\na = 1\n";
    assert_eq!(
        problems(&schema, block),
        vec!["unknown key cship.model.symbl", "unknown key cship.nope"]
    );
}

#[test]
fn checker_allows_free_form_maps_from_the_schema() {
    let schema = Schema::new();
    let block = "[cship.account.labels]\n\"Any Org\" = \"work\"\n\n\
                 [cship.model.family_style]\nanything = \"red\"\n\n\
                 [cship.usage_limits.model_formats]\nwhatever = \"{pct}%\"\n";
    assert!(problems(&schema, block).is_empty());
}

#[test]
fn checker_follows_arrays_and_nested_tables() {
    let schema = Schema::new();
    let block = "[cship.cost.total_cost_usd]\nstyle = \"red\"\nbogus = 1\n";
    assert_eq!(
        problems(&schema, block),
        vec!["unknown key cship.cost.total_cost_usd.bogus"]
    );
}

#[test]
fn checker_reports_unknown_tokens_and_allows_dynamic_ones() {
    let schema = Schema::new();
    let block = "[cship]\nlines = [\"$cship.model $cship.usage_limits.model.fable $git_branch\", \
                 \"$cship.modle\"]\nformat = \"$cship.cost$line_break$cship.cots\"\n";
    let mut found = problems(&schema, block);
    found.sort();
    assert_eq!(
        found,
        vec![
            "unknown token cship.format: $cship.cots",
            "unknown token cship.lines[1]: $cship.modle",
        ]
    );
    assert!(!is_known_token("cship.usage_limits.model."));
}

#[test]
fn checker_reports_type_errors_and_non_cship_blocks() {
    let schema = Schema::new();
    let wrong_type = problems(&schema, "[cship.context_bar]\nwidth = \"wide\"\n");
    assert_eq!(wrong_type.len(), 1);
    assert!(
        wrong_type[0].starts_with("does not deserialize"),
        "{wrong_type:?}"
    );
    let other = problems(&schema, "[features]\nx = true\n");
    assert_eq!(other.len(), 1);
    assert!(other[0].starts_with("no [cship] table"), "{other:?}");
}

#[test]
fn titled_blocks_are_cship_config_only_for_cship_file_names() {
    let doc = "```toml [cship.toml]\n[cship]\n```\n\
               ```toml [~/.config/starship.toml]\n[cship]\n```\n\
               ```toml [~/.codex/config.toml]\n[x]\n```\n\
               ```toml\n[cship]\n```\n\
               ```tomlish\n[x]\n```\n";
    let blocks = toml_blocks_with_info(doc);
    let flags: Vec<bool> = blocks.iter().map(TomlBlock::is_cship_config).collect();
    assert_eq!(flags, vec![true, true, false, true]);
    assert_eq!(blocks[0].line, 1);
    assert_eq!(blocks[3].line, 10);
}
