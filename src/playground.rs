//! Render a statusline from in-memory text: the Claude Code session JSON and a
//! config file's contents. Used by the browser playground on cship.dev (the
//! `wasm/` crate), and natively by tests that check it against the binary.
//!
//! The render is offline by design. `[cship.usage_limits] stdin_only` is forced
//! on, so usage limits come only from the session JSON's `rate_limits` and no
//! credential is read. In the browser, Starship passthrough and other
//! subprocesses render nothing (see `crate::passthrough` and
//! `crate::platform`).

use crate::config::CshipConfig;

/// The cship version this renderer was built from.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Render `stdin_json` with the config in `config_toml` and return the text
/// `cship` prints, without the trailing newline.
///
/// `config_toml` is read like a `cship.toml` file: a `[cship]` section (which
/// also covers a whole `starship.toml`) or the legacy section-less format.
/// `width` sets the terminal width used by `$fill`, as `[cship] width` would;
/// it is the only width source in the browser.
pub fn render(stdin_json: &str, config_toml: &str, width: Option<u16>) -> anyhow::Result<String> {
    let ctx = crate::context::from_reader(stdin_json.as_bytes())
        .map_err(|e| anyhow::anyhow!("failed to parse Claude Code session JSON: {e}"))?;
    let mut cfg = crate::config::parse_cship_toml(config_toml)
        .map_err(|e| anyhow::anyhow!("malformed TOML: {e}"))?;
    apply_overrides(&mut cfg, width);

    let lines = cfg.lines.as_deref().unwrap_or(&[]);
    if cfg.format.is_none() && lines.is_empty() {
        return Ok(String::new());
    }
    Ok(crate::renderer::render(lines, &ctx, &cfg))
}

/// Make the render offline and pin its width.
fn apply_overrides(cfg: &mut CshipConfig, width: Option<u16>) {
    cfg.usage_limits
        .get_or_insert_with(Default::default)
        .stdin_only = Some(true);
    if width.is_some() {
        cfg.width = width;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = include_str!("../tests/fixtures/sample_input_full.json");

    #[test]
    fn test_render_model_only() {
        let out = render(FULL, "[cship]\nlines = [\"$cship.model\"]\n", None).unwrap();
        assert_eq!(crate::ansi::strip_ansi(&out), "Opus");
    }

    #[test]
    fn test_render_without_lines_is_empty() {
        assert_eq!(render(FULL, "", None).unwrap(), "");
    }

    #[test]
    fn test_render_reports_bad_input() {
        let err = render("{not json", "", None).unwrap_err().to_string();
        assert!(err.contains("session JSON"), "{err}");
        let err = render(FULL, "[cship\n", None).unwrap_err().to_string();
        assert!(err.contains("malformed TOML"), "{err}");
    }

    #[test]
    fn test_overrides_force_stdin_only_and_width() {
        let mut cfg = CshipConfig::default();
        apply_overrides(&mut cfg, Some(120));
        assert_eq!(cfg.usage_limits.unwrap().stdin_only, Some(true));
        assert_eq!(cfg.width, Some(120));

        let mut cfg = CshipConfig {
            width: Some(90),
            ..Default::default()
        };
        apply_overrides(&mut cfg, None);
        assert_eq!(cfg.width, Some(90));
    }
}
