pub mod account;
pub mod agent;
pub mod compactions;
pub mod context_bar;
pub mod context_window;
pub mod cost;
pub mod cycle_mode;
pub mod effort;
pub mod git_branch;
pub mod model;
pub mod peak_usage;
pub mod session;
pub mod usage_limits;
pub mod vim;
pub mod workspace;

/// All native cship module names — used by `cship explain` to enumerate modules.
/// Names MUST exactly match the `render_module()` match arms below.
pub const ALL_NATIVE_MODULES: &[&str] = &[
    "cship.model",
    "cship.model.display_name",
    "cship.model.id",
    "cship.cost",
    "cship.cost.total_cost_usd",
    "cship.cost.total_duration_ms",
    "cship.cost.total_duration",
    "cship.cost.total_api_duration_ms",
    "cship.cost.total_api_duration",
    "cship.cost.total_lines_added",
    "cship.cost.total_lines_removed",
    "cship.context_bar",
    "cship.context_window.used_percentage",
    "cship.context_window.remaining_percentage",
    "cship.context_window.size",
    "cship.context_window.total_input_tokens",
    "cship.context_window.total_output_tokens",
    "cship.context_window.exceeds_200k",
    "cship.context_window.current_usage.input_tokens",
    "cship.context_window.current_usage.output_tokens",
    "cship.context_window.current_usage.cache_creation_input_tokens",
    "cship.context_window.current_usage.cache_read_input_tokens",
    "cship.context_window.used_tokens",
    "cship.vim",
    "cship.vim.mode",
    "cship.agent",
    "cship.agent.name",
    "cship.effort",
    "cship.effort.level",
    "cship.cycle_mode",
    "cship.cwd",
    "cship.session_id",
    "cship.transcript_path",
    "cship.version",
    "cship.output_style",
    "cship.workspace.current_dir",
    "cship.workspace.project_dir",
    "cship.git_branch",
    "cship.usage_limits",
    "cship.usage_limits.per_model",
    "cship.usage_limits.opus",
    "cship.usage_limits.sonnet",
    "cship.usage_limits.fable",
    "cship.usage_limits.cowork",
    "cship.usage_limits.oauth_apps",
    "cship.usage_limits.extra_usage",
    "cship.usage_limits.five_hour",
    "cship.usage_limits.seven_day",
    "cship.usage_limits.session",
    "cship.usage_limits.weekly",
    "cship.peak_usage",
    "cship.account",
    "cship.compactions",
    "cship.compactions.auto",
    "cship.compactions.manual",
];

/// Static dispatch registry — the ONLY file modified when adding a new native module.
/// [Source: architecture.md#Module System Architecture]
pub fn render_module(
    name: &str,
    ctx: &crate::context::Context,
    cfg: &crate::config::CshipConfig,
) -> Option<String> {
    match name {
        "cship.model" => model::render(ctx, cfg),
        "cship.model.display_name" => model::render_display_name(ctx, cfg),
        "cship.model.id" => model::render_id(ctx, cfg),
        // Cost module — main alias and sub-fields
        "cship.cost" => cost::render(ctx, cfg),
        "cship.cost.total_cost_usd" => cost::render_total_cost_usd(ctx, cfg),
        "cship.cost.total_duration_ms" | "cship.cost.total_duration" => {
            cost::render_total_duration_ms(ctx, cfg)
        }
        "cship.cost.total_api_duration_ms" | "cship.cost.total_api_duration" => {
            cost::render_total_api_duration_ms(ctx, cfg)
        }
        "cship.cost.total_lines_added" => cost::render_total_lines_added(ctx, cfg),
        "cship.cost.total_lines_removed" => cost::render_total_lines_removed(ctx, cfg),
        // Context bar — progress bar with threshold styling
        "cship.context_bar" => context_bar::render(ctx, cfg),
        // Context window sub-fields
        "cship.context_window.used_percentage" => context_window::render_used_percentage(ctx, cfg),
        "cship.context_window.remaining_percentage" => {
            context_window::render_remaining_percentage(ctx, cfg)
        }
        "cship.context_window.size" => context_window::render_size(ctx, cfg),
        "cship.context_window.total_input_tokens" => {
            context_window::render_total_input_tokens(ctx, cfg)
        }
        "cship.context_window.total_output_tokens" => {
            context_window::render_total_output_tokens(ctx, cfg)
        }
        "cship.context_window.exceeds_200k" => context_window::render_exceeds_200k(ctx, cfg),
        "cship.context_window.current_usage.input_tokens" => {
            context_window::render_current_usage_input_tokens(ctx, cfg)
        }
        "cship.context_window.current_usage.output_tokens" => {
            context_window::render_current_usage_output_tokens(ctx, cfg)
        }
        "cship.context_window.current_usage.cache_creation_input_tokens" => {
            context_window::render_current_usage_cache_creation_input_tokens(ctx, cfg)
        }
        "cship.context_window.current_usage.cache_read_input_tokens" => {
            context_window::render_current_usage_cache_read_input_tokens(ctx, cfg)
        }
        "cship.context_window.used_tokens" => context_window::render_used_tokens(ctx, cfg),
        // Vim module — mode display
        "cship.vim" => vim::render(ctx, cfg),
        "cship.vim.mode" => vim::render_mode(ctx, cfg),
        // Agent module — agent name display
        "cship.agent" => agent::render(ctx, cfg),
        "cship.agent.name" => agent::render_name(ctx, cfg),
        // Effort module — reasoning effort level display
        "cship.effort" => effort::render(ctx, cfg),
        "cship.effort.level" => effort::render_level(ctx, cfg),
        // Cycle mode module: the agent's active mode (Antigravity's `cycle_mode`)
        "cship.cycle_mode" => cycle_mode::render(ctx, cfg),
        // Session identity modules
        "cship.cwd" => session::render_cwd(ctx, cfg),
        "cship.session_id" => session::render_session_id(ctx, cfg),
        "cship.transcript_path" => session::render_transcript_path(ctx, cfg),
        "cship.version" => session::render_version(ctx, cfg),
        "cship.output_style" => session::render_output_style(ctx, cfg),
        // Workspace modules
        "cship.workspace.current_dir" => workspace::render_current_dir(ctx, cfg),
        "cship.workspace.project_dir" => workspace::render_project_dir(ctx, cfg),
        // Git branch module: read from .git/HEAD, no subprocess
        "cship.git_branch" => git_branch::render(ctx, cfg),
        // Usage limits module — non-blocking thread dispatch for live API data
        "cship.usage_limits" => usage_limits::render(ctx, cfg),
        "cship.usage_limits.per_model" => usage_limits::render_per_model(ctx, cfg),
        "cship.usage_limits.opus" => usage_limits::render_opus(ctx, cfg),
        "cship.usage_limits.sonnet" => usage_limits::render_sonnet(ctx, cfg),
        "cship.usage_limits.fable" => usage_limits::render_fable(ctx, cfg),
        // Generic model-scoped weekly limit, keyed like `UsageLimitsData::model_weekly_limits`.
        // Not in ALL_NATIVE_MODULES: the key set comes from the API, not from cship.
        model if model.starts_with("cship.usage_limits.model.") => {
            let key = &model["cship.usage_limits.model.".len()..];
            usage_limits::render_scoped_model(ctx, cfg, &key.to_lowercase())
        }
        "cship.usage_limits.cowork" => usage_limits::render_cowork(ctx, cfg),
        "cship.usage_limits.oauth_apps" => usage_limits::render_oauth_apps(ctx, cfg),
        "cship.usage_limits.extra_usage" => usage_limits::render_extra_usage(ctx, cfg),
        "cship.usage_limits.five_hour" | "cship.usage_limits.session" => {
            usage_limits::render_five_hour(ctx, cfg)
        }
        "cship.usage_limits.seven_day" | "cship.usage_limits.weekly" => {
            usage_limits::render_seven_day(ctx, cfg)
        }
        "cship.peak_usage" => peak_usage::render(ctx, cfg),
        "cship.account" => account::render(ctx, cfg),
        // Compactions module: counted from the transcript JSONL
        "cship.compactions" => compactions::render(ctx, cfg),
        "cship.compactions.auto" => compactions::render_auto(ctx, cfg),
        "cship.compactions.manual" => compactions::render_manual(ctx, cfg),
        other => {
            tracing::warn!("cship: unknown native module '{other}' — skipping");
            None
        }
    }
}

/// Spawn `fetch_fn` on a new thread and wait up to 2 seconds for the result.
///
/// Returns `None` on API error or timeout, logging a warning in both cases.
/// `module_name` is used as the log prefix (e.g. `"cship.account"`).
///
/// Shared by modules that perform non-blocking network fetches with a cache-miss
/// fallback. Currently used by `account`; `usage_limits` has its own copy that
/// should be migrated in a follow-up.
const FETCH_TIMEOUT_SECS: u64 = 2;

pub(crate) fn fetch_with_timeout<T, F>(module_name: &str, fetch_fn: F) -> Option<T>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        tx.send(fetch_fn()).ok();
    });
    match rx.recv_timeout(std::time::Duration::from_secs(FETCH_TIMEOUT_SECS)) {
        Ok(Ok(data)) => Some(data),
        Ok(Err(e)) => {
            tracing::warn!("{module_name}: API fetch failed: {e}");
            None
        }
        Err(_) => {
            tracing::warn!("{module_name}: API fetch timed out after {FETCH_TIMEOUT_SECS}s");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::CshipConfig;
    use crate::context::{Context, Model};

    #[test]
    fn test_dispatch_to_model_module_with_display_name_returns_some() {
        let ctx = Context {
            model: Some(Model {
                display_name: Some("Sonnet".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let cfg = CshipConfig::default();
        let result = render_module("cship.model", &ctx, &cfg);
        assert!(result.is_some());
        assert!(result.unwrap().contains("Sonnet"));
    }

    #[test]
    fn test_unknown_module_name_returns_none() {
        let ctx = Context::default();
        let cfg = CshipConfig::default();
        assert!(render_module("cship.unknown_future_module", &ctx, &cfg).is_none());
    }

    #[test]
    fn test_total_duration_alias_equivalent_to_total_duration_ms() {
        // total_duration is an accepted alias for total_duration_ms (issue #162).
        // Both names must produce byte-identical output for the same context.
        let ctx = Context {
            cost: Some(crate::context::Cost {
                total_duration_ms: Some(90_000),
                ..Default::default()
            }),
            ..Default::default()
        };
        let cfg = CshipConfig::default();
        let canonical = render_module("cship.cost.total_duration_ms", &ctx, &cfg);
        let alias = render_module("cship.cost.total_duration", &ctx, &cfg);
        assert_eq!(canonical, alias);
        assert_eq!(canonical, Some("1m30s".to_string()));
    }

    #[test]
    fn test_total_api_duration_alias_equivalent_to_total_api_duration_ms() {
        let ctx = Context {
            cost: Some(crate::context::Cost {
                total_api_duration_ms: Some(2300),
                ..Default::default()
            }),
            ..Default::default()
        };
        let cfg = CshipConfig::default();
        let canonical = render_module("cship.cost.total_api_duration_ms", &ctx, &cfg);
        let alias = render_module("cship.cost.total_api_duration", &ctx, &cfg);
        assert_eq!(canonical, alias);
        assert_eq!(canonical, Some("2s".to_string()));
    }
}
