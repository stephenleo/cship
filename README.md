<div align="center">

# ⚓ CShip (pronounced "sea ship")

[![CI](https://img.shields.io/github/actions/workflow/status/stephenleo/cship/ci.yml?branch=main&label=CI&style=flat-square)](https://github.com/stephenleo/cship/actions/workflows/ci.yml)
[![Crates.io version](https://img.shields.io/crates/v/cship?style=flat-square)](https://crates.io/crates/cship)
[![Crates downloads](https://img.shields.io/crates/d/cship?label=crates%20downloads&style=flat-square)](https://crates.io/crates/cship)
[![GitHub release](https://img.shields.io/github/v/release/stephenleo/cship?style=flat-square)](https://github.com/stephenleo/cship/releases/latest)
[![GitHub downloads](https://img.shields.io/github/downloads/stephenleo/cship/total?label=github%20downloads&style=flat-square)](https://github.com/stephenleo/cship/releases)
[![License](https://img.shields.io/github/license/stephenleo/cship?style=flat-square)](https://github.com/stephenleo/cship/blob/main/LICENSE)

**A beautiful, fully customizable statusline for Claude Code**<br>
*Starship-style TOML config, themeable colours, Nerd Font glyphs, and tunable cost/context/usage thresholds.*

<img src="./docs/examples/demo.gif" alt="cship statusline demo: a Starship passthrough row above native cship modules, with the context bar, cost and usage limits moving from normal to warn to critical">

</div>

`cship` renders a live statusline for [Claude Code](https://claude.ai/code) sessions, showing session cost, context window usage, model name, API usage limits, and more, all configured in a simple TOML file.

## ⏱️ Try it in 30 seconds

```sh
curl -fsSL https://cship.dev/install.sh | bash   # binary, starter config, Claude Code wiring
cship explain                                    # preview every module against a sample session
```

Then open a new Claude Code session. The installer adds the cship `statusLine` to `~/.claude/settings.json` when that file exists (on Windows it also creates the file when `~/.claude` exists); otherwise it prints the line to add yourself. On Windows run `irm https://cship.dev/install.ps1 | iex`; with a Rust toolchain, `cargo install cship`. Details are under [Install](#-install).

To try a different look, `cship preset --list` names the built-in configs and `cship preset tokyo-night -o ~/.config/cship.toml --force` switches to one (the old file is backed up first). `cship preset` needs cship 2.1.0 or later; check with `cship --version`. To compare the looks first, `cship preset --preview` renders every preset in your terminal with a sample session (cship 3.1.0 or later).

## 🤔 Why cship?

| | cship | [ccstatusline](https://github.com/sirmalloc/ccstatusline) | [CCometixLine](https://github.com/Haleclipse/CCometixLine) | [claude-powerline](https://github.com/Owloops/claude-powerline) | [claude-hud](https://github.com/jarrodwatts/claude-hud) |
|---|---|---|---|---|---|
| Config format | TOML in Starship syntax (`cship.toml`, or `[cship]` sections in `starship.toml`) | JSON, edited in a TUI | TOML, edited in a TUI | JSON | JSON |
| Runtime needed to render | None (native Rust binary) | Node.js or Bun | None (native Rust binary) | Node.js 18+ | Node.js 22.18+ |
| Reuses Starship modules | Yes: any module (`$git_branch`, `$python`, ...) or the whole prompt | Not documented | Not documented | Not documented | Not documented |
| Codex CLI status line | Yes | Not documented | Not documented | Not documented | Not documented |
| Usage limits | 5h and 7d windows, 7-day per-model breakdown, extra usage | 5h and weekly, weekly per-model, extra usage, forecasts | 5h and weekly, with pace | 5h and weekly, with pace | Subscriber rate limits with reset time |
| Inspect what it renders | `cship explain` | Live preview in its TUI | `ccline preview` | `CLAUDE_POWERLINE_DEBUG=1` | `/hud` replays the last render |

Each of these projects does some things cship does not; the table covers the points where cship differs. Entries for other projects come from their READMEs as of December 2026, and "Not documented" means the README does not mention it. If an entry is out of date, please [open an issue](https://github.com/stephenleo/cship/issues).

### Key features
- 🎨 Fully Customizable: configure every module with Starship-compatible TOML. Colors, symbols and thresholds are all yours.
- ⚡ Blazing Fast: written in Rust with a ≤10ms render budget that CI checks on every pull request. A render of every offline module, as a spawned process, takes a median of 1.8 ms on a 4-vCPU Intel Xeon (2.1 GHz) Linux VM.
- 🔌 Starship Passthrough: embed any [Starship](https://starship.rs) module (git_branch, directory, language runtimes) right next to native cship modules.
- 💰 Session Insights: track cost, context window usage, API limits, vim mode, agent name, and more from Claude Code's live JSON feed, each with its own warn and critical thresholds and colors.

## 🚀 Install

### ⚡ Method 1a: curl installer (macOS / Linux)

```sh
curl -fsSL https://cship.dev/install.sh | bash
```

Auto-detects your OS and architecture (macOS arm64/x86_64, Linux x86_64/aarch64), downloads the binary to `~/.local/bin/cship`, creates a starter config at `~/.config/cship.toml` (the `default` preset, unless the file already exists), and wires cship into the coding agents it finds: the `statusLine` entry in `~/.claude/settings.json` for Claude Code (only when that file already exists), the status line provider in `~/.codex/config.toml` for [Codex](https://cship.dev/codex) 0.171.0+, and the `statusLine` entry in `~/.gemini/antigravity-cli/settings.json` for [Antigravity CLI](https://cship.dev/antigravity) when that directory exists. With more than one installed, it asks which to configure (all of them by default; every agent found when run non-interactively).

<details>
<summary>Optional dependencies (Starship, libsecret-tools)</summary>

[Starship](https://starship.rs) powers passthrough modules, and `libsecret-tools` on Linux is a keyring fallback for usage limits. The installer handles them as follows:

- **Interactive terminal:** the installer prompts you for each.
- **`--yes` / `-y`:** auto-installs all optional deps without prompting:
  ```sh
  curl -fsSL https://cship.dev/install.sh | bash -s -- --yes
  ```
- **Non-interactive** (Docker `RUN`, CI pipelines, no TTY): optional deps are skipped automatically; the installer prints instructions for manual installation.

</details>

### 🪟 Method 1b: PowerShell installer (Windows)

Run this one-liner in PowerShell (5.1 or later):

```powershell
irm https://cship.dev/install.ps1 | iex
```

Installs to `%USERPROFILE%\.local\bin\cship.exe`, writes config to `%USERPROFILE%\.config\cship.toml`, and registers the statusline in `%USERPROFILE%\.claude\settings.json`, Codex's `%USERPROFILE%\.codex\config.toml` and/or Antigravity CLI's `%USERPROFILE%\.gemini\antigravity-cli\settings.json`, the same way.

> You can inspect the script before running: [install.ps1](https://cship.dev/install.ps1)

### 🧩 Method 1c: Install from inside Claude Code (plugin)

Run these in a Claude Code session (macOS, Linux and Windows):

```
/plugin marketplace add stephenleo/cship
/plugin install cship@cship
/cship:setup
```

`/cship:setup` checks whether `cship` is on your PATH. If it is missing, the skill explains what the installer above does and asks you to run it yourself in your terminal (or with Claude Code's `!` prefix), since the installer can prompt for optional extras. It then adds `"statusLine": {"type": "command", "command": "cship"}` to your Claude Code `settings.json` (under `CLAUDE_CONFIG_DIR` when set) if no `statusLine` is set there, and runs `cship explain` to confirm. An existing `statusLine` is never replaced.

### 📦 Method 2: cargo install

Requires the Rust toolchain.

```sh
cargo install cship
```

With [cargo-binstall](https://github.com/cargo-bins/cargo-binstall) installed, `cargo binstall cship` is faster: it downloads the prebuilt release binary for your platform instead of compiling, into the same `~/.cargo/bin`.

After installing with `cargo` on **macOS / Linux**, wire the statusline manually in `~/.claude/settings.json`:

```json
{
  "statusLine": { "type": "command", "command": "cship" }
}
```

After installing with `cargo` on **Windows**, wire the statusline manually in `%USERPROFILE%\\.claude\\settings.json`:

```json
{
  "statusLine": { "type": "command", "command": "cship" }
}
```

### ❄️ Method 3: Nix

With [Nix](https://nixos.org) and flakes enabled, run cship straight from the repository:

```sh
nix run github:stephenleo/cship
```

Arguments go after `--`, for example `nix run github:stephenleo/cship -- explain`.

To put `cship` on your PATH, install it into your profile:

```sh
nix profile install github:stephenleo/cship
```

With home-manager in a flake, add cship as an input and the package to `home.packages` (with your flake's `inputs` passed to your home-manager modules):

```nix
# flake.nix
inputs.cship.url = "github:stephenleo/cship";

# home.nix
home.packages = [ inputs.cship.packages.${pkgs.stdenv.hostPlatform.system}.default ];
```

The flake builds cship from source for Linux (x86_64, aarch64) and Apple silicon macOS, so the first run compiles it. Then add the `statusLine` entry to your Claude Code `settings.json` as shown for `cargo` above.

### 🍺 Method 4: Homebrew (macOS / Linux)

The formula lives in this repository, so tap it by URL:

```sh
brew tap stephenleo/cship https://github.com/stephenleo/cship
brew install stephenleo/cship/cship
```

It installs the prebuilt release binary for your OS and CPU (macOS arm64/x86_64, Linux x86_64/aarch64), so no Rust toolchain is needed. `brew update && brew upgrade cship` moves to a new release once the formula has been updated for it. Homebrew does not write a config or touch your Claude Code settings, so create a starter config with `cship preset default -o ~/.config/cship.toml` and add the `statusLine` entry to your Claude Code `settings.json` as shown for `cargo` above.

### 🗑️ Uninstall

```sh
cship uninstall
```

Removes the `cship` binary from `~/.local/bin` and `~/.cargo/bin` (on Windows also `%LOCALAPPDATA%\Programs\cship`), cship's cache directories under `~/.claude/projects`, and the cship status line from each coding agent: the `statusLine` entry in `~/.claude/settings.json` (Claude Code) and `~/.gemini/antigravity-cli/settings.json` (Antigravity CLI), and the `[mcp_servers.cship]` server and `tui.status_line_provider` setting that `cship codex-setup` added to `$CODEX_HOME/config.toml` (default `~/.codex/config.toml`). When `CLAUDE_CONFIG_DIR` is set, the `statusLine` entry in that directory's `settings.json` is removed too. An entry is removed only when it runs cship, so a status line from another tool is kept and reported. Each file is backed up next to itself as `<name>.cship-backup-<timestamp>` before it changes, a symlinked file stays a symlink, and Codex's `config.toml` keeps its comments, formatting and the `features.tui_extensions_statusline` flag. Your `cship.toml` and `[cship.*]` sections in `starship.toml` are left in place. A binary installed by Homebrew or Nix is removed with `brew uninstall cship` or `nix profile remove cship`.

## ⚙️ Configuration

- The default config file is `~/.config/cship.toml` (on Windows: `%USERPROFILE%\.config\cship.toml`).
- You can also place a `cship.toml` in your project root for per-project overrides.
- The `lines` array defines the rows of your statusline.
- Each element is a format string mixing `$cship.<module>` tokens (native cship modules) with Starship module tokens (e.g. `$git_branch`).
- Start from the [Showcase](#-showcase) config below, or pick any ready-to-use config at **[cship.dev/showcase](https://cship.dev/showcase)**. Each is a built-in preset (2.1.0+): `cship preset --list` names them and `cship preset <name> -o ~/.config/cship.toml` writes one.

### 🧩 Available modules

Everything in the [Claude Code status line documentation](https://code.claude.com/docs/en/statusline#available-data) is available as a `$cship.<module>` token for you to mix and match in the `lines` format strings. Here are the most popular ones:

| Token | Description |
|-------|-------------|
| `$starship_prompt` | Full rendered Starship prompt (all configured modules in one row) |
| `$omp_prompt` | Full rendered [Oh My Posh](https://ohmyposh.dev) prompt in one row, for Oh My Posh users ([setup](https://cship.dev/passthrough#omp-prompt)) |
| `$cship.model` | Claude model name |
| `$cship.cost` | Session cost (configurable currency; default `$X.XX`) |
| `$cship.context_bar` | Visual progress bar of context window usage |
| `$cship.context_window` | Context window tokens (used/total) |
| `$cship.context_window.used_tokens` | Real token count in context with percentage (e.g. `8%(79k/1000k)`) |
| `$cship.cost.total_lines_added` | Lines added this session |
| `$cship.cost.total_lines_removed` | Lines removed this session |
| `$cship.usage_limits` | API usage limits (5hr / 7-day, plus per-model and extra-usage when available) |
| `$cship.usage_limits.per_model` | 7-day per-model breakdown (opus / sonnet / cowork / oauth, plus model-scoped weekly limits such as fable) |
| `$cship.usage_limits.fable` | Fable weekly limit alone (any model-scoped limit: `$cship.usage_limits.model.<name>`) |
| `$cship.usage_limits.extra_usage` | Extra-credits section with `{active}` indicator |
| `$cship.usage_limits.session` / `.weekly` | The 5h / 7d window alone, colored by its own utilization (aliases: `.five_hour` / `.seven_day`; supports a `{bar}`) |
| `$cship.account` | Authenticated Anthropic account (work/personal); map org names via `labels` |
| `$cship.peak_usage` | Peak-time indicator (US Pacific business hours) |
| `$cship.compactions` | Context compactions this session, with `{auto}` / `{manual}` split (from the transcript) |
| `$cship.agent` | Sub-agent name |
| `$cship.effort` | Reasoning effort level (`low`/`medium`/`high`/`xhigh`/`max`) |
| `$cship.cycle_mode` | Active agent mode (`plan`/`auto`/`accept-edits`), sent by Antigravity CLI |
| `$cship.session` | Session identity info |
| `$cship.workspace` | Workspace/project directory |
| `$cship.git_branch` | Git branch of the session's directory, read from `.git/HEAD` (no Starship needed) |

Full configuration reference: **https://cship.dev**

## 🤖 Codex CLI

cship can also render in the [Codex CLI](https://github.com/openai/codex) footer, using the same config. Register it as an MCP status line provider:

```sh
codex mcp add cship -- cship codex-mcp
```

Then select **cship** in `/statusline`. On Codex before 0.178.0, first enable **Custom status line** in `/experimental` and restart the TUI. Setup details and differences from Claude Code: **https://cship.dev/codex**

## 🛸 Antigravity CLI

cship also renders the status line of Google's [Antigravity CLI](https://antigravity.google/docs/cli/statusline) (`agy`), with the same config. Add it to `~/.gemini/antigravity-cli/settings.json`:

```json
{ "statusLine": { "type": "command", "command": "cship" } }
```

Effort, cost, the Gemini quota (as `$cship.usage_limits`), compactions and the active mode (as `$cship.cycle_mode`) are read from agy's own fields, and the Claude login is never used there. Setup details and differences from Claude Code: **https://cship.dev/antigravity**

## 🖥️ Claude Desktop app (experimental)

The Claude Desktop Code tab has no terminal, so it doesn't show your `statusLine`. The `cship-desktop` plugin draws your cship output as a band above the prompt there instead, with the same config:

```
/plugin marketplace add stephenleo/cship
/plugin install cship-desktop@cship
```

It needs `cship` on the app's `PATH` or where the installer or `cargo install` puts it (`~/.local/bin`, `~/.cargo/bin`), and a Claude Code version with [mods](https://code.claude.com/docs/en/plugins/mods/overview). In a terminal it draws nothing, since your `statusLine` is already there. Differences from the terminal: **https://cship.dev/faq#desktop-app**

## 🔍 Debugging

Run `cship doctor` first when the statusline is blank or ignores a setting. It checks that Claude Code, Codex CLI and Antigravity CLI run cship as their status line, that the command each one runs resolves to this cship binary, which config file is used and whether it parses, and every config key cship does not know, with the closest known key as a suggestion (`cship.context_bar.widht`, did you mean `width`?). When the layout uses `$cship.usage_limits` or `$cship.account`, it also checks that an OAuth token can be found, without printing it. Each line is `ok`, `warn` or `fail` with a one-line fix, and the command exits with 1 when a check fails. It never writes any file.

```sh
cship doctor
```

Run `cship explain` to inspect what cship sees from Claude Code's context JSON. It helps when a module shows nothing or behaves unexpectedly.

```sh
cship explain
```

To show someone your status line, run `cship share`. It prints a [playground](https://cship.dev/playground) link with your config loaded, which they can open, edit and copy:

```sh
cship share
```

It looks for the config in the current directory and its parents, then for the global one (`--config <path>` overrides this), and keeps only the `[cship]` and `[cship.*]` tables, so your other Starship settings stay out of the link. The config is stored in the URL fragment, which browsers don't send to the server. Anyone with the link can read it, so remove anything private first. Modules the playground can't render are named in a note on stderr, so `cship share` can be piped into a clipboard tool.

To check the installed binary version:

```sh
cship --version   # or: cship -v
```

## ✨ Showcase

The recommended setup, end to end. Top row: `$starship_prompt` running Starship's [Catppuccin Powerline preset](https://starship.rs/presets/catppuccin-powerline). Bottom row: model, effort, cost, context bar, usage limits and a peak-hours indicator, with thresholds that escalate from cool to warn to critical as budgets fill.

<img src="./docs/examples/01.png" alt="Hero cship statusline example" width="600">

```sh
cship preset hero -o ~/.config/cship.toml
```

<details>
<summary>View config</summary>

**`~/.config/cship.toml`**

```toml
[cship]
lines = [
  "$starship_prompt",
  "$cship.model $cship.effort $cship.cost $cship.context_bar $cship.usage_limits $cship.peak_usage",
]

[cship.model]
symbol = " "
style  = "bold cyan"

[cship.effort]
symbol      = "⚡ "
style       = "fg:#7dcfff"
high_style  = "fg:#e0af68"
xhigh_style = "bold fg:#e0af68"
max_style   = "bold fg:#f7768e"

[cship.context_bar]
symbol             = " "
filled_char        = "●"
empty_char         = "○"
format             = "[$symbol$value]($style)"
width              = 10
style              = "fg:#7dcfff"
warn_threshold     = 40.0
warn_style         = "fg:#e0af68"
critical_threshold = 70.0
critical_style     = "bold fg:#f7768e"

[cship.cost]
symbol             = "💰 "
style              = "fg:#a9b1d6"
warn_threshold     = 10
warn_style         = "fg:#e0af68"
critical_threshold = 50
critical_style     = "bold fg:#f7768e"

[cship.usage_limits]
five_hour_format   = " 5h {pct}% ({reset})"
seven_day_format   = " 7d {pct}% ({reset})"
separator          = " "
warn_threshold     = 50.0
warn_style         = "fg:#e0af68"
critical_threshold = 80.0
critical_style     = "bold fg:#f7768e"

[cship.peak_usage]
symbol = "⏰ "
style  = "fg:#e0af68"
```

The matching `~/.config/starship.toml` is on the [Showcase page](https://cship.dev/showcase#_1-hero-recommended).

</details>

**More configs** with screenshots (Minimal, Git-Aware Developer, Cost Guardian, Material Hex, Tokyo Night, Nerd Fonts): **[cship.dev/showcase](https://cship.dev/showcase)**. Each one is also a built-in preset: run `cship preset --list` (2.1.0+) to see them.

**Try configs in your browser** on the **[playground](https://cship.dev/playground)**, which runs cship compiled to WebAssembly against sample sessions.

**Share yours:** show off your setup with the [Share your statusline](https://github.com/stephenleo/cship/issues/new?template=showcase.yml) form.

## 📚 Full documentation

→ **[cship.dev](https://cship.dev)**

Complete configuration reference, format string syntax, all module options, and examples.

---

If you found this project useful, please give us a star ⭐ on [GitHub](https://github.com/stephenleo/cship)!

If you find bugs or have suggestions, open an issue or submit a pull request. Contributions are very welcome!

Before submitting a PR, run the following to match what CI checks:

```sh
cargo fmt && cargo clippy -- -D warnings && cargo test && cargo build --release
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for full details.

## 💡 Inspiration
- Inspired by [starship](https://starship.rs), built with Rust and the [Claude Code status line API](https://code.claude.com/docs/en/statusline).

## 📄 License

Apache-2.0
