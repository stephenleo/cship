---
layout: home

hero:
  name: "⚓ CShip"
  tagline: "A beautiful, fully customizable statusline for Claude Code"
  actions:
    - theme: brand
      text: Get Started
      link: /#install-curl
    - theme: alt
      text: Configure
      link: /configuration

features:
  - icon: 🎨
    title: Fully Customizable
    details: Configure every module with Starship-compatible TOML. Colors, symbols and thresholds are all yours.
  - icon: ⚡
    title: Blazing Fast
    details: Written in Rust with a ≤10ms render budget that CI checks on every pull request. A render of every offline module takes a median of 1.8 ms on a 4-vCPU Linux VM.
  - icon: 🔌
    title: Prompt Passthrough
    details: Embed any Starship module (git_branch, directory, language runtimes) right next to native CShip modules, or your whole Oh My Posh prompt.
  - icon: 💰
    title: Session Insights
    details: Track cost, context window usage, API limits, vim mode, agent name, and more — all from Claude Code's live JSON feed.
---

## What is CShip?

`cship` renders a live statusline for [Claude Code](https://claude.ai/code) sessions.

It reads Claude Code's session JSON from stdin and renders styled text using a simple TOML config file — the same format as [Starship](https://starship.rs).

If you've already invested in Starship customization, CShip slots right in: add `[cship.*]` sections to your existing `starship.toml` (or use a dedicated `~/.config/cship.toml`), reference native CShip modules alongside any Starship module, and get a unified statusline that speaks both languages.

## Try it in 30 seconds {#try-it}

```sh
curl -fsSL https://cship.dev/install.sh | bash   # binary, starter config, Claude Code wiring
cship explain                                    # preview every module against a sample session
```

Then open a new Claude Code session. The installer adds the cship `statusLine` to `~/.claude/settings.json` when that file exists (on Windows it also creates the file when `~/.claude` exists); otherwise it prints the line to add yourself. On Windows run `irm https://cship.dev/install.ps1 | iex`; with a Rust toolchain, `cargo install cship`; with Nix, `nix profile install github:stephenleo/cship`; with Homebrew, `brew install stephenleo/cship/cship` after tapping the repo. Details are under [Install](#install-curl).

To try configs before installing anything, open the [Playground](/playground), which runs cship in your browser.

## Why CShip? {#why-cship}

| | CShip | [ccstatusline](https://github.com/sirmalloc/ccstatusline) | [CCometixLine](https://github.com/Haleclipse/CCometixLine) | [claude-powerline](https://github.com/Owloops/claude-powerline) | [claude-hud](https://github.com/jarrodwatts/claude-hud) |
|---|---|---|---|---|---|
| Config format | TOML in Starship syntax (`cship.toml`, or `[cship]` sections in `starship.toml`) | JSON, edited in a TUI | TOML, edited in a TUI | JSON | JSON |
| Runtime needed to render | None (native Rust binary) | Node.js or Bun | None (native Rust binary) | Node.js 18+ | Node.js 22.18+ |
| Reuses Starship modules | Yes: any module (`$git_branch`, `$python`, ...) or the whole prompt | Not documented | Not documented | Not documented | Not documented |
| Codex CLI status line | Yes ([setup](/codex)) | Not documented | Not documented | Not documented | Not documented |
| Usage limits | 5h and 7d windows, 7-day per-model breakdown, extra usage | 5h and weekly, weekly per-model, extra usage, forecasts | 5h and weekly, with pace | 5h and weekly, with pace | Subscriber rate limits with reset time |
| Inspect what it renders | [`cship explain`](#debugging) | Live preview in its TUI | `ccline preview` | `CLAUDE_POWERLINE_DEBUG=1` | `/hud` replays the last render |

Each of these projects does some things CShip does not; the table covers the points where CShip differs. Entries for other projects come from their READMEs as of December 2026, and "Not documented" means the README does not mention it. If an entry is out of date, please [open an issue](https://github.com/stephenleo/cship/issues).

## Install {#install-curl}

### macOS / Linux {#install-macos-linux}

```sh
curl -fsSL https://cship.dev/install.sh | bash
```

Auto-detects your OS and architecture (macOS arm64/x86_64, Linux x86_64/aarch64), downloads the binary to `~/.local/bin/cship`, creates a starter config at `~/.config/cship.toml` (the `default` preset, unless the file already exists), and wires cship into the coding agents it finds: the `statusLine` entry in `~/.claude/settings.json` for Claude Code (only when that file already exists), the status line provider in `~/.codex/config.toml` for [Codex](https://cship.dev/codex) 0.171.0+, and the `statusLine` entry in `~/.gemini/antigravity-cli/settings.json` for [Antigravity CLI](/antigravity) when that directory exists. With more than one installed, it asks which to configure (all of them by default; every agent found when run non-interactively).

::: details Optional dependencies (Starship, libsecret-tools)
[Starship](https://starship.rs) powers passthrough modules, and `libsecret-tools` on Linux is a keyring fallback for usage limits. The installer handles them as follows:

- **Interactive terminal:** the installer prompts you for each.
- **`--yes` / `-y`:** auto-installs all optional deps without prompting:
  ```sh
  curl -fsSL https://cship.dev/install.sh | bash -s -- --yes
  ```
- **Non-interactive** (Docker `RUN`, CI pipelines, no TTY): optional deps are skipped automatically; the installer prints instructions for manual installation.
:::

### Windows {#install-windows}

Run this one-liner in PowerShell (5.1 or later):

```powershell
irm https://cship.dev/install.ps1 | iex
```

Installs to `%USERPROFILE%\.local\bin\cship.exe`, writes config to `%USERPROFILE%\.config\cship.toml`, and registers the statusline in `%USERPROFILE%\.claude\settings.json`, Codex's `%USERPROFILE%\.codex\config.toml` and/or Antigravity CLI's `%USERPROFILE%\.gemini\antigravity-cli\settings.json`, the same way.

> You can inspect the script before running: [install.ps1](https://cship.dev/install.ps1)

### Install from inside Claude Code {#install-plugin}

Run these in a Claude Code session (macOS, Linux and Windows):

```
/plugin marketplace add stephenleo/cship
/plugin install cship@cship
/cship:setup
```

`/cship:setup` checks whether `cship` is on your PATH. If it is missing, the skill explains what the installer above does and asks you to run it yourself in your terminal (or with Claude Code's `!` prefix), since the installer can prompt for optional extras. It then adds `"statusLine": {"type": "command", "command": "cship"}` to your Claude Code `settings.json` (under `CLAUDE_CONFIG_DIR` when set) if no `statusLine` is set there, and runs `cship explain` to confirm. An existing `statusLine` is never replaced.

### Cargo Install {#install-cargo}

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

### Nix {#install-nix}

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

### Homebrew {#install-homebrew}

The formula lives in this repository, so tap it by URL:

```sh
brew tap stephenleo/cship https://github.com/stephenleo/cship
brew install stephenleo/cship/cship
```

It installs the prebuilt release binary for your OS and CPU (macOS arm64/x86_64, Linux x86_64/aarch64), so no Rust toolchain is needed. `brew update && brew upgrade cship` moves to a new release once the formula has been updated for it. Homebrew does not write a config or touch your Claude Code settings, so create a starter config with `cship preset default -o ~/.config/cship.toml` and add the `statusLine` entry to your Claude Code `settings.json` as shown for `cargo` above.

### Uninstall {#uninstall}

```sh
cship uninstall
```

Removes the `cship` binary from `~/.local/bin` and `~/.cargo/bin` (on Windows also `%LOCALAPPDATA%\Programs\cship`), cship's cache directories under `~/.claude/projects`, and the cship status line from each coding agent: the `statusLine` entry in `~/.claude/settings.json` (Claude Code) and `~/.gemini/antigravity-cli/settings.json` (Antigravity CLI), and the `[mcp_servers.cship]` server and `tui.status_line_provider` setting that `cship codex-setup` added to `$CODEX_HOME/config.toml` (default `~/.codex/config.toml`). When `CLAUDE_CONFIG_DIR` is set, the `statusLine` entry in that directory's `settings.json` is removed too. An entry is removed only when it runs cship, so a status line from another tool is kept and reported. Each file is backed up next to itself as `<name>.cship-backup-<timestamp>` before it changes, a symlinked file stays a symlink, and Codex's `config.toml` keeps its comments, formatting and the `features.tui_extensions_statusline` flag. Your `cship.toml` and `[cship.*]` sections in `starship.toml` are left in place. A binary installed by Homebrew or Nix is removed with `brew uninstall cship` or `nix profile remove cship`.

## Nerd Fonts (optional)

CShip supports [Nerd Fonts](https://www.nerdfonts.com) — patched fonts that add thousands of icons your terminal can render as glyphs. With a Nerd Font active, you can use icon symbols as `symbol` values in any module config instead of plain text or emoji.

**Install a Nerd Font:**

1. Download any font from **[nerdfonts.com](https://www.nerdfonts.com/font-downloads)** (popular picks: JetBrainsMono Nerd Font, FiraCode Nerd Font, Hack Nerd Font)
2. Install it on your system and set it as your terminal's font
3. Use Nerd Font glyphs in your `cship.toml`:

```toml
[cship.model]
symbol = "󰚩 "   # nf-md-robot

[cship.context_bar]
symbol = " "   # nf-oct-cpu
```

::: tip Finding more glyphs
Browse [nerdfonts.com/cheat-sheet](https://www.nerdfonts.com/cheat-sheet) to find any icon and paste it directly into your `cship.toml`.
:::

→ The [Showcase](/showcase#_7-nerd-fonts) has a full Nerd Fonts config example.

## Quick Start

Create `~/.config/cship.toml` (on Windows: `%USERPROFILE%\.config\cship.toml`):

```toml
[cship]
lines = ["$cship.model  $cship.cost  $cship.context_bar"]

[cship.cost]
warn_threshold     = 2.0
warn_style         = "yellow"
critical_threshold = 5.0
critical_style     = "bold red"

[cship.context_bar]
width              = 10
warn_threshold     = 40.0
warn_style         = "yellow"
critical_threshold = 70.0
critical_style     = "bold red"
```

Open a Claude Code session — your statusline will show the model name, session cost (turning yellow at $2, red at $5), and a 10-character context bar (warming up at 40%, going critical at 70%).

To start from one of the built-in configs instead, run `cship preset --list` (cship 2.1.0+) and write one with `cship preset <name> -o ~/.config/cship.toml`.

→ [Full Configuration Reference](/configuration)
→ [Showcase — ready-to-use configs](/showcase)

## Debugging

Run `cship doctor` first when the statusline is blank or ignores a setting. It checks that Claude Code, Codex CLI and Antigravity CLI run cship as their status line, that the command each one runs resolves to this CShip binary, which config file is used and whether it parses, and every config key cship does not know, with the closest known key as a suggestion (`cship.context_bar.widht`, did you mean `width`?). When the layout uses `$cship.usage_limits` or `$cship.account`, it also checks that an OAuth token can be found, without printing it. Each line is `ok`, `warn` or `fail` with a one-line fix, and the command exits with 1 when a check fails. It never writes any file.

```sh
cship doctor
```

Run `cship explain` to inspect what CShip sees from Claude Code's context JSON:

```sh
cship explain
```

This shows each module's current rendered value, the config file path in use, and any warnings about missing data or misconfiguration.

To show someone your status line, run `cship share`. It prints a [playground](/playground) link with your config loaded, which they can open, edit and copy:

```sh
cship share
```

It looks for the config in the current directory and its parents, then for the global one (`--config <path>` overrides this), and keeps only the `[cship]` and `[cship.*]` tables, so your other Starship settings stay out of the link. The config is stored in the URL fragment, which browsers don't send to the server. Anyone with the link can read it, so remove anything private first. Modules the [playground can't render](/playground#limits) are named in a note on stderr, so `cship share` can be piped into a clipboard tool.

To check the installed binary version:

```sh
cship --version   # or: cship -v
```

## Inspired by [Starship](https://starship.rs)