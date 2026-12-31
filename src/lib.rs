// The browser build (`wasm/`) stubs out the network, credential and subprocess
// paths, which leaves their helpers unused there. The native build still checks
// them for dead code.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

/// Logs a `tracing::warn!` the first time this call site runs, then never again in the
/// process. For config problems that would otherwise repeat on every render.
#[macro_export]
macro_rules! warn_once {
    ($($arg:tt)+) => {{
        static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            tracing::warn!($($arg)+);
        }
    }};
}

pub mod account;
pub mod ansi;
pub mod bar;
pub mod cache;
pub mod clock;
// Native-only CLI subcommands: they read and write files, talk over stdio or
// install a tracing subscriber, none of which the browser build can do.
#[cfg(not(target_arch = "wasm32"))]
pub mod codex;
pub mod config;
pub mod context;
#[cfg(test)]
mod doc_blocks;
#[cfg(test)]
mod docs_examples;
#[cfg(not(target_arch = "wasm32"))]
pub mod doctor;
#[cfg(not(target_arch = "wasm32"))]
pub mod explain;
pub mod format;
pub mod modules;
#[cfg(not(target_arch = "wasm32"))]
pub mod passthrough;
pub mod platform;
pub mod playground;
pub mod preset;
pub mod renderer;
#[cfg(not(target_arch = "wasm32"))]
pub mod share;
pub mod terminal;
#[cfg(not(target_arch = "wasm32"))]
pub mod uninstall;
pub mod usage_limits;
pub mod usage_limits_state;

/// The browser has no `starship` or `oh-my-posh` binary to run, so Starship
/// passthrough tokens, `$starship_prompt` and `$omp_prompt` render nothing there.
#[cfg(target_arch = "wasm32")]
pub mod passthrough {
    pub fn render_passthrough(_name: &str, _ctx: &crate::context::Context) -> Option<String> {
        None
    }

    pub fn render_starship_prompt(
        _ctx: &crate::context::Context,
        _cfg: &crate::config::CshipConfig,
    ) -> Option<String> {
        None
    }

    pub fn render_omp_prompt(
        _ctx: &crate::context::Context,
        _cfg: &crate::config::CshipConfig,
    ) -> Option<String> {
        None
    }
}
