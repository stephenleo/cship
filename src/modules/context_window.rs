use crate::config::{ContextWindowConfig, CshipConfig, SubfieldConfig};
use crate::context::{Context, ContextWindow};

const DEFAULT_EXCEEDS_SYMBOL: &str = ">200k";
const DEFAULT_USED_TOKENS_FORMAT: &str = "{pct}%({used}k/{size}k)";

fn is_disabled(cfg: &CshipConfig) -> bool {
    cfg.context_window
        .as_ref()
        .and_then(|c| c.disabled)
        .unwrap_or(false)
}

fn apply_cw_style(content: &str, cfg: &CshipConfig) -> String {
    crate::ansi::apply_style(
        content,
        cfg.context_window.as_ref().and_then(|c| c.style.as_deref()),
    )
}

/// Renders `$cship.context_window.used_percentage` — integer percentage, no `%` sign.
pub fn render_used_percentage(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    if is_disabled(cfg) {
        return None;
    }
    let cw_cfg = cfg.context_window.as_ref();
    let sub_cfg = cw_cfg.and_then(|c| c.used_percentage.as_ref());
    if sub_cfg.and_then(|c| c.disabled).unwrap_or(false) {
        return None;
    }
    let val = match ctx
        .context_window
        .as_ref()
        .and_then(|cw| cw.used_percentage)
    {
        Some(v) => v,
        None => {
            tracing::warn!("cship.context_window.used_percentage: value absent from context");
            return None;
        }
    };
    let val_str = format!("{:.0}", val);
    crate::format::render_styled_value(
        &val_str,
        Some(val),
        sub_cfg,
        cw_cfg.map(|c| c as &dyn crate::config::HasThresholdStyle),
    )
}

/// Renders `$cship.context_window.remaining_percentage` — integer percentage, no `%` sign.
///
/// ## `invert_threshold` contract
///
/// When [`crate::config::ContextWindowSubfieldConfig::invert_threshold`] is `true`:
/// - `warn_threshold`, `warn_style`, `critical_threshold`, and `critical_style` are resolved
///   from the **sub-field config only** (`[cship.context_window.remaining_percentage]`).
///   Parent [`crate::config::ContextWindowConfig`] threshold values are **not** inherited — they live in the
///   non-inverted domain (high = bad), whereas this sub-field treats low values as bad.
///   Inheriting parent thresholds would incorrectly invert the semantics.
/// - Base `style` **still falls back to the parent** [`crate::config::ContextWindowConfig`]`.style` when not
///   set on the sub-field. Style inheritance is domain-independent and safe.
pub fn render_remaining_percentage(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    if is_disabled(cfg) {
        return None;
    }
    let cw_cfg = cfg.context_window.as_ref();
    let sub_cfg = cw_cfg.and_then(|c| c.remaining_percentage.as_ref());
    if sub_cfg.and_then(|c| c.disabled).unwrap_or(false) {
        return None;
    }
    let val = match ctx
        .context_window
        .as_ref()
        .and_then(|cw| cw.remaining_percentage)
    {
        Some(v) => v,
        None => {
            tracing::warn!("cship.context_window.remaining_percentage: value absent from context");
            return None;
        }
    };
    let val_str = format!("{:.0}", val);
    crate::format::render_styled_value(
        &val_str,
        Some(val),
        sub_cfg,
        cw_cfg.map(|c| c as &dyn crate::config::HasThresholdStyle),
    )
}

/// Renders `$cship.context_window.used_tokens` — real token count from `current_usage`.
///
/// Computes: `input_tokens + cache_creation_input_tokens + cache_read_input_tokens`
/// from `current_usage`, combined with `used_percentage` and `context_window_size`.
/// Default output: `8%(79k/1000k)`. The sub-field `format` accepts the `{pct}`,
/// `{used}` and `{size}` placeholders (`{used}`/`{size}` in thousands, rounded);
/// unknown `{...}` placeholders are left as-is, as in `usage_limits` formats.
/// A `format` without `$` variables is the value itself and gets the threshold
/// style as a whole; a `format` with `$value` etc. takes the module format path.
/// Returns `None` when `current_usage` is absent (before first API call).
// Explicit `match` arms are intentional per CLAUDE.md convention — all absent-data paths use
// explicit `match`, not `?`. Suppress clippy::question_mark for the silent-None arms.
#[allow(clippy::question_mark)]
pub fn render_used_tokens(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    if is_disabled(cfg) {
        return None;
    }
    let cw_cfg = cfg.context_window.as_ref();
    let sub_cfg = cw_cfg.and_then(|c| c.used_tokens.as_ref());
    if sub_cfg.and_then(|c| c.disabled).unwrap_or(false) {
        return None;
    }
    let cw = match ctx.context_window.as_ref() {
        Some(cw) => cw,
        None => {
            tracing::warn!("cship.context_window.used_tokens: context_window absent from context");
            return None;
        }
    };
    let cu = match cw.current_usage.as_ref() {
        Some(cu) => cu,
        None => {
            tracing::warn!(
                "cship.context_window.used_tokens: current_usage absent from context_window"
            );
            return None;
        }
    };
    let used = cu.input_tokens.unwrap_or(0)
        + cu.cache_creation_input_tokens.unwrap_or(0)
        + cu.cache_read_input_tokens.unwrap_or(0);
    let size = match cw.context_window_size {
        Some(v) => v,
        None => {
            tracing::warn!(
                "cship.context_window.used_tokens: context_window_size absent from context"
            );
            return None;
        }
    };
    let pct = cw.used_percentage.unwrap_or(0.0);
    let pct_str = format!("{:.0}", pct);
    let used_str = ((used + 500) / 1000).to_string();
    let size_str = ((size + 500) / 1000).to_string();
    let fill = |fmt: &str| {
        fmt.replace("{pct}", &pct_str)
            .replace("{used}", &used_str)
            .replace("{size}", &size_str)
    };
    let parent = cw_cfg.map(|c| c as &dyn crate::config::HasThresholdStyle);
    match sub_cfg.and_then(|c| c.format.as_deref()) {
        // Plain template (no `$` variables and no `[...](style)` spans): the
        // filled-in template is the value, styled as a whole with the threshold
        // style, like the default output.
        Some(fmt) if !fmt.contains('$') && !fmt.contains('[') => {
            crate::format::render_styled_value_with_format(
                &fill(fmt),
                Some(pct),
                sub_cfg,
                parent,
                None,
            )
        }
        // Module format (`$value`, `$style`, `[...](style)` spans): placeholders are filled in and
        // `$value` stays the default `{pct}%({used}k/{size}k)` rendering.
        Some(fmt) => crate::format::render_styled_value_with_format(
            &fill(DEFAULT_USED_TOKENS_FORMAT),
            Some(pct),
            sub_cfg,
            parent,
            Some(&fill(fmt)),
        ),
        None => crate::format::render_styled_value(
            &fill(DEFAULT_USED_TOKENS_FORMAT),
            Some(pct),
            sub_cfg,
            parent,
        ),
    }
}

/// Renders `$cship.context_window.size` — reads `context_window_size` field (not `size`).
pub fn render_size(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    if is_disabled(cfg) {
        return None;
    }
    let cw_cfg = cfg.context_window.as_ref();
    let sub_cfg = cw_cfg.and_then(|c| c.size.as_ref());
    if sub_cfg.and_then(|c| c.disabled).unwrap_or(false) {
        return None;
    }
    let val = match ctx
        .context_window
        .as_ref()
        .and_then(|cw| cw.context_window_size)
    {
        Some(v) => v,
        None => {
            tracing::warn!("cship.context_window.size: context_window_size absent from context");
            return None;
        }
    };
    let val_str = val.to_string();
    crate::format::render_styled_value(
        &val_str,
        Some(val as f64),
        sub_cfg,
        cw_cfg.map(|c| c as &dyn crate::config::HasThresholdStyle),
    )
}

/// Shared renderer for the integer token-count fields.
///
/// `name` is the token path after `cship.context_window.` (used in the warn message), `sub`
/// picks the field's sub-config and `value` reads the field from the context. Disabled
/// (module or sub-field) returns a silent `None`; an absent value warns and returns `None`.
fn render_token_field(
    ctx: &Context,
    cfg: &CshipConfig,
    name: &str,
    sub: fn(&ContextWindowConfig) -> Option<&SubfieldConfig>,
    value: fn(&ContextWindow) -> Option<u64>,
) -> Option<String> {
    if is_disabled(cfg) {
        return None;
    }
    let cw_cfg = cfg.context_window.as_ref();
    let sub_cfg = cw_cfg.and_then(sub);
    if sub_cfg.and_then(|c| c.disabled).unwrap_or(false) {
        return None;
    }
    let val = match ctx.context_window.as_ref().and_then(value) {
        Some(v) => v,
        None => {
            tracing::warn!("cship.context_window.{name}: value absent from context");
            return None;
        }
    };
    let val_str = val.to_string();
    crate::format::render_styled_value(
        &val_str,
        Some(val as f64),
        sub_cfg,
        cw_cfg.map(|c| c as &dyn crate::config::HasThresholdStyle),
    )
}

/// Renders `$cship.context_window.total_input_tokens`.
pub fn render_total_input_tokens(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_token_field(
        ctx,
        cfg,
        "total_input_tokens",
        |c| c.total_input_tokens.as_ref(),
        |cw| cw.total_input_tokens,
    )
}

/// Renders `$cship.context_window.total_output_tokens`.
pub fn render_total_output_tokens(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_token_field(
        ctx,
        cfg,
        "total_output_tokens",
        |c| c.total_output_tokens.as_ref(),
        |cw| cw.total_output_tokens,
    )
}

/// Renders `$cship.context_window.exceeds_200k`.
///
/// CRITICAL: `exceeds_200k_tokens` is a TOP-LEVEL field on `Context`, NOT inside `context_window`.
/// Returns None when false or absent (no tracing::warn! — false is a valid expected state).
/// When true, renders configurable symbol (default: ">200k").
pub fn render_exceeds_200k(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    if is_disabled(cfg) {
        return None;
    }
    let exceeds = ctx.exceeds_200k_tokens.unwrap_or(false);
    if !exceeds {
        return None; // false is normal — no warn
    }
    let cw_cfg = cfg.context_window.as_ref();
    let symbol_str = cw_cfg
        .and_then(|c| c.symbol.as_deref())
        .unwrap_or(DEFAULT_EXCEEDS_SYMBOL);
    if let Some(fmt) = cw_cfg.and_then(|c| c.format.as_deref()) {
        let style = cw_cfg.and_then(|c| c.style.as_deref());
        return crate::format::apply_module_format(fmt, Some(symbol_str), Some(symbol_str), style);
    }
    Some(apply_cw_style(symbol_str, cfg))
}

/// Renders `$cship.context_window.current_usage.input_tokens`.
pub fn render_current_usage_input_tokens(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_token_field(
        ctx,
        cfg,
        "current_usage.input_tokens",
        |c| c.current_usage_input_tokens.as_ref(),
        |cw| cw.current_usage.as_ref().and_then(|cu| cu.input_tokens),
    )
}

/// Renders `$cship.context_window.current_usage.output_tokens`.
pub fn render_current_usage_output_tokens(ctx: &Context, cfg: &CshipConfig) -> Option<String> {
    render_token_field(
        ctx,
        cfg,
        "current_usage.output_tokens",
        |c| c.current_usage_output_tokens.as_ref(),
        |cw| cw.current_usage.as_ref().and_then(|cu| cu.output_tokens),
    )
}

/// Renders `$cship.context_window.current_usage.cache_creation_input_tokens`.
pub fn render_current_usage_cache_creation_input_tokens(
    ctx: &Context,
    cfg: &CshipConfig,
) -> Option<String> {
    render_token_field(
        ctx,
        cfg,
        "current_usage.cache_creation_input_tokens",
        |c| c.current_usage_cache_creation_input_tokens.as_ref(),
        |cw| {
            cw.current_usage
                .as_ref()
                .and_then(|cu| cu.cache_creation_input_tokens)
        },
    )
}

/// Renders `$cship.context_window.current_usage.cache_read_input_tokens`.
pub fn render_current_usage_cache_read_input_tokens(
    ctx: &Context,
    cfg: &CshipConfig,
) -> Option<String> {
    render_token_field(
        ctx,
        cfg,
        "current_usage.cache_read_input_tokens",
        |c| c.current_usage_cache_read_input_tokens.as_ref(),
        |cw| {
            cw.current_usage
                .as_ref()
                .and_then(|cu| cu.cache_read_input_tokens)
        },
    )
}

#[cfg(test)]
#[path = "context_window_tests.rs"]
mod tests;
