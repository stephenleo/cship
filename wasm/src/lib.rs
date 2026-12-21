//! WebAssembly entry points for the playground on cship.dev
//! (`docs/playground.md`).
//!
//! Build with `wasm/build.sh`, which writes the module and its JS glue to
//! `docs/.vitepress/wasm/`. The render itself lives in `cship::playground`, so
//! native tests cover the same code path the browser runs.

use wasm_bindgen::prelude::*;

/// Render `stdin_json` (a Claude Code session payload) with the config in
/// `config_toml` and return the ANSI text `cship` prints. `width` is the
/// terminal width in columns for `$fill`; omit it to use `[cship] width` or 80.
///
/// Throws a JS `Error` with a readable message for malformed JSON or TOML.
#[wasm_bindgen]
pub fn render(stdin_json: &str, config_toml: &str, width: Option<u16>) -> Result<String, JsError> {
    cship::playground::render(stdin_json, config_toml, width)
        .map_err(|e| JsError::new(&format!("{e:#}")))
}

/// The built-in presets as a JSON array of `{ name, description, toml }`, in
/// the order `cship preset --list` shows them.
#[wasm_bindgen]
pub fn presets() -> String {
    let list: Vec<serde_json::Value> = cship::preset::PRESETS
        .iter()
        .map(|p| {
            serde_json::json!({
                "name": p.name,
                "description": p.description(),
                "toml": p.toml,
            })
        })
        .collect();
    serde_json::Value::Array(list).to_string()
}

/// The cship version this module was built from.
#[wasm_bindgen]
pub fn version() -> String {
    cship::playground::VERSION.to_string()
}
