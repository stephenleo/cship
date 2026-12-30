//! Render the `[cship.cycle_mode]` module.
//!
//! `$cship.cycle_mode` shows the agent's active mode from the top-level
//! `cycle_mode` stdin field. Antigravity CLI sends `accept-edits`, `auto` or
//! `plan`, and omits the field in its default mode. Any host that sends the
//! field gets it rendered.
//!
//! An absent field means the default mode, which is a normal state, so the
//! module returns `None` and logs at `tracing::debug!` rather than `warn!`.
use crate::config::{CshipConfig, CycleModeConfig};
use crate::context::Context;

/// Built-in style for `plan` mode.
const DEFAULT_PLAN_STYLE: &str = "bold cyan";
/// Built-in style for `auto` mode.
const DEFAULT_AUTO_STYLE: &str = "bold yellow";
/// Built-in style for `accept-edits` mode.
const DEFAULT_ACCEPT_EDITS_STYLE: &str = "bold purple";

/// Resolve the style for `mode`: the matching per-mode style, then the base
/// `style`, then the mode's built-in default. An unknown mode gets the base
/// `style` only. Matching ignores case.
fn resolve_style<'a>(mode: &str, cfg: Option<&'a CycleModeConfig>) -> Option<&'a str> {
    let (per_mode, default) = match mode.to_lowercase().as_str() {
        "plan" => (
            cfg.and_then(|c| c.plan_style.as_deref()),
            DEFAULT_PLAN_STYLE,
        ),
        "auto" => (
            cfg.and_then(|c| c.auto_style.as_deref()),
            DEFAULT_AUTO_STYLE,
        ),
        "accept-edits" => (
            cfg.and_then(|c| c.accept_edits_style.as_deref()),
            DEFAULT_ACCEPT_EDITS_STYLE,
        ),
        _ => return cfg.and_then(|c| c.style.as_deref()),
    };
    per_mode
        .or(cfg.and_then(|c| c.style.as_deref()))
        .or(Some(default))
}

/// Renders `$cship.cycle_mode`: the mode string with optional symbol and style.
pub fn render(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    let mode_cfg = cfg.cycle_mode.as_ref();

    // Disabled check: silent
    if mode_cfg.and_then(|c| c.disabled).unwrap_or(false) {
        return None;
    }

    let mode = match ctx.cycle_mode.as_deref() {
        Some(m) if !m.is_empty() => m,
        _ => {
            tracing::debug!("cship.cycle_mode: cycle_mode absent (default mode)");
            return None;
        }
    };

    let symbol = mode_cfg.and_then(|c| c.symbol.as_deref());
    let style = resolve_style(mode, mode_cfg);

    if let Some(fmt) = mode_cfg.and_then(|c| c.format.as_deref()) {
        return crate::format::apply_module_format(fmt, Some(mode), symbol, style);
    }

    let symbol_str = symbol.unwrap_or("");
    let content = format!("{symbol_str}{mode}");
    Some(crate::ansi::apply_style(&content, style))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ansi;

    fn ctx_with_mode(mode: &str) -> Context {
        Context {
            cycle_mode: Some(mode.to_string()),
            ..Default::default()
        }
    }

    fn cfg_with(c: CycleModeConfig) -> CshipConfig {
        CshipConfig {
            cycle_mode: Some(c),
            ..Default::default()
        }
    }

    #[test]
    fn test_plan_uses_default_style() {
        let result = render(&ctx_with_mode("plan"), &CshipConfig::default());
        assert_eq!(result, Some(ansi::apply_style("plan", Some("bold cyan"))));
    }

    #[test]
    fn test_auto_uses_default_style() {
        let result = render(&ctx_with_mode("auto"), &CshipConfig::default());
        assert_eq!(result, Some(ansi::apply_style("auto", Some("bold yellow"))));
    }

    #[test]
    fn test_accept_edits_uses_default_style() {
        let result = render(&ctx_with_mode("accept-edits"), &CshipConfig::default());
        assert_eq!(
            result,
            Some(ansi::apply_style("accept-edits", Some("bold purple")))
        );
    }

    #[test]
    fn test_unknown_mode_renders_as_is_with_base_style() {
        let ctx = ctx_with_mode("yolo");
        assert_eq!(
            render(&ctx, &CshipConfig::default()),
            Some("yolo".to_string())
        );
        let cfg = cfg_with(CycleModeConfig {
            style: Some("green".to_string()),
            plan_style: Some("red".to_string()),
            ..Default::default()
        });
        assert_eq!(
            render(&ctx, &cfg),
            Some(ansi::apply_style("yolo", Some("green")))
        );
    }

    #[test]
    fn test_absent_returns_none() {
        assert_eq!(render(&Context::default(), &CshipConfig::default()), None);
    }

    #[test]
    fn test_empty_returns_none() {
        assert_eq!(render(&ctx_with_mode(""), &CshipConfig::default()), None);
    }

    #[test]
    fn test_disabled_returns_none() {
        let cfg = cfg_with(CycleModeConfig {
            disabled: Some(true),
            ..Default::default()
        });
        assert_eq!(render(&ctx_with_mode("plan"), &cfg), None);
    }

    #[test]
    fn test_per_mode_style_overrides() {
        let cfg = cfg_with(CycleModeConfig {
            style: Some("dim".to_string()),
            plan_style: Some("red".to_string()),
            auto_style: Some("green".to_string()),
            accept_edits_style: Some("blue".to_string()),
            ..Default::default()
        });
        for (mode, style) in [("plan", "red"), ("auto", "green"), ("accept-edits", "blue")] {
            assert_eq!(
                render(&ctx_with_mode(mode), &cfg),
                Some(ansi::apply_style(mode, Some(style))),
                "mode {mode}"
            );
        }
    }

    #[test]
    fn test_base_style_beats_builtin_default() {
        let cfg = cfg_with(CycleModeConfig {
            style: Some("white".to_string()),
            ..Default::default()
        });
        assert_eq!(
            render(&ctx_with_mode("plan"), &cfg),
            Some(ansi::apply_style("plan", Some("white")))
        );
    }

    #[test]
    fn test_mode_match_ignores_case() {
        let result = render(&ctx_with_mode("PLAN"), &CshipConfig::default());
        assert_eq!(result, Some(ansi::apply_style("PLAN", Some("bold cyan"))));
    }

    #[test]
    fn test_symbol_and_format() {
        let cfg = cfg_with(CycleModeConfig {
            symbol: Some("⏸ ".to_string()),
            ..Default::default()
        });
        assert_eq!(
            render(&ctx_with_mode("plan"), &cfg),
            Some(ansi::apply_style("⏸ plan", Some("bold cyan")))
        );

        let cfg = cfg_with(CycleModeConfig {
            format: Some("[$value mode]($style)".to_string()),
            ..Default::default()
        });
        assert_eq!(
            render(&ctx_with_mode("auto"), &cfg),
            Some(ansi::apply_style("auto mode", Some("bold yellow")))
        );
    }
}
