use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "cship", about = "Claude Code statusline renderer")]
struct Cli {
    /// Print cship version and exit
    #[arg(short = 'v', long = "version")]
    version: bool,

    /// Path to starship.toml config file. Bypasses automatic discovery.
    #[arg(long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Show each native module's current rendered value and config source.
    Explain,
    /// Check host wiring, the binary, the config and credentials, and say what to fix.
    ///
    /// Exits 1 when a check fails. Never writes any file.
    Doctor,
    /// Print a cship.dev playground link with your config loaded.
    ///
    /// The config is in the URL fragment, so nothing is sent or written.
    Share,
    /// Remove the cship binary, caches and status line entries (Claude Code, Codex, Antigravity CLI).
    Uninstall,
    /// Print the JSON schema for the `[cship]` config section (editor autocomplete).
    ConfigSchema,
    /// Serve the statusline to Codex CLI as a stdio MCP server.
    ///
    /// Register with: codex mcp add cship -- cship codex-mcp
    CodexMcp,
    /// Register cship as Codex CLI's status line provider in config.toml.
    ///
    /// Adds only settings that are not set yet and backs up the file first.
    CodexSetup {
        /// Codex home directory. Defaults to $CODEX_HOME, then ~/.codex.
        #[arg(long, value_name = "PATH")]
        codex_home: Option<PathBuf>,
    },
    /// Print, preview or write a built-in config (`cship preset --list` shows them).
    ///
    /// Example: cship preset tokyo-night -o ~/.config/cship.toml
    Preset {
        /// Preset to print, preview or write.
        #[arg(
            value_parser = preset_names(),
            required_unless_present_any = ["list", "preview"],
            conflicts_with = "list"
        )]
        name: Option<String>,
        /// List the presets with a one-line description each.
        #[arg(short = 'l', long)]
        list: bool,
        /// Render the preset (every preset without a name) with a sample session.
        #[arg(long, conflicts_with_all = ["list", "output"])]
        preview: bool,
        /// Write the preset to this file instead of printing it.
        #[arg(short = 'o', long, value_name = "PATH")]
        output: Option<PathBuf>,
        /// Replace an existing --output file (it is backed up first).
        #[arg(long, requires = "output")]
        force: bool,
    },
}

/// The preset names, with their descriptions, as accepted values for `cship preset`.
fn preset_names() -> clap::builder::PossibleValuesParser {
    clap::builder::PossibleValuesParser::new(
        cship::preset::PRESETS
            .iter()
            .map(|p| clap::builder::PossibleValue::new(p.name).help(p.description())),
    )
}

fn main() {
    // Initialize tracing subscriber — stderr ONLY.
    // Must be called before any tracing:: macro. Respects RUST_LOG env var.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    // Parse CLI args — must happen before any fallible operations.
    let cli = Cli::parse();

    if cli.version {
        println!("cship {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    match cli.command {
        Some(Commands::Explain) => {
            let output = cship::explain::run(cli.config.as_deref());
            if !output.is_empty() {
                println!("{output}");
            }
        }
        Some(Commands::Doctor) => {
            let code = cship::doctor::run(cli.config.as_deref());
            if code != 0 {
                std::process::exit(code);
            }
        }
        Some(Commands::Share) => {
            let code = cship::share::run(cli.config.as_deref());
            if code != 0 {
                std::process::exit(code);
            }
        }
        Some(Commands::Uninstall) => {
            cship::uninstall::run();
        }
        Some(Commands::ConfigSchema) => {
            println!("{}", cship::config::schema_json());
        }
        Some(Commands::CodexMcp) => {
            // CLI-action subcommand: stdout carries the JSON-RPC channel.
            if let Err(e) = cship::codex::run(cli.config.as_deref()) {
                tracing::error!("cship codex-mcp: I/O error: {e}");
                std::process::exit(1);
            }
        }
        Some(Commands::CodexSetup { codex_home }) => {
            let code = cship::codex::setup(codex_home.as_deref());
            if code != 0 {
                std::process::exit(code);
            }
        }
        Some(Commands::Preset {
            name,
            list,
            preview,
            output,
            force,
        }) => {
            if list {
                println!("{}", cship::preset::list());
                return;
            }
            if preview {
                cship::preset::preview(name.as_deref());
                return;
            }
            // clap requires a name unless --list or --preview is given.
            let name = name.unwrap_or_default();
            let code = cship::preset::run(&name, output.as_deref(), force);
            if code != 0 {
                std::process::exit(code);
            }
        }
        None => {
            let ctx = match cship::context::from_stdin() {
                Ok(ctx) => ctx,
                Err(e) => {
                    tracing::error!("cship: failed to parse Claude Code session JSON: {e}");
                    std::process::exit(1);
                }
            };

            let workspace_dir = ctx
                .workspace
                .as_ref()
                .and_then(|w| w.current_dir.as_deref());

            let cfg = match cship::config::discover_and_load(
                workspace_dir,
                cli.config.as_deref().and_then(|p| p.to_str()),
            ) {
                Ok(cfg) => cfg,
                Err(e) => {
                    tracing::error!("cship: failed to load config: {e}");
                    std::process::exit(1);
                }
            };

            // Render and emit — main.rs is the SOLE owner of stdout.
            // println! is the ONLY stdout write in the rendering pipeline.
            let lines = cfg.lines.as_deref().unwrap_or(&[]);
            if cfg.format.is_some() || !lines.is_empty() {
                let output = cship::renderer::render(lines, &ctx, &cfg);
                if !output.is_empty() {
                    println!("{output}");
                }
            }
        }
    }
}
