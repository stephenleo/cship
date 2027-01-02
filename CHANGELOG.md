# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).

## [Unreleased]

## [3.1.0] - 2027-01-03

### Added
- Added `cship preset --preview`, which renders every built-in preset in your terminal, each under its name and description, and `cship preset <name> --preview`, which renders one. It uses the sample session that `cship explain` embeds, reads no credential, calls no usage API and writes no cache, so usage limits and the account stay empty. Starship and Oh My Posh run in the current directory when they are on `PATH`; when one is missing, a line under the preset names it. `--preview` cannot be combined with `-o` or `--list` ([#287](https://github.com/stephenleo/cship/issues/287))
- Added `cship share`, which prints a `https://cship.dev/playground#config=…` link with your config loaded, so a status line can be shared as one line of text. It looks for the config in the current directory and its parents, then for the global one, or takes `--config`. It keeps only the `[cship]` and `[cship.*]` tables, so other Starship settings are not in the link, and a `cship.toml` without a `[cship]` table is shared whole. Modules the playground can't render are named in a note on stderr. It makes no network request and writes no file, and it exits with 1 when there is no config or it does not parse. A comment is left out when it may belong to a dropped setting, so a commented-out key at the end of another table is not put in the link. The showcase issue form now asks for this link ([#281](https://github.com/stephenleo/cship/issues/281))
- Added `$cship.cycle_mode`, which shows the agent's active mode from the top-level `cycle_mode` field that Antigravity CLI sends (`plan`, `auto` or `accept-edits`), so the mode agy's own status line shows is kept under cship. agy omits the field in its default mode, and the token then renders nothing. Each mode has its own default color (`plan` bold cyan, `auto` bold yellow, `accept-edits` bold purple), set with `plan_style`, `auto_style` and `accept_edits_style` under `[cship.cycle_mode]`, which also takes `style`, `symbol`, `format` and `disabled`. Any other value is shown as sent, with the base `style` ([#279](https://github.com/stephenleo/cship/issues/279))
- Added `cship doctor`, which checks whether cship is set up correctly and says what to fix. It reports whether Claude Code (`~/.claude/settings.json`), Codex CLI (`$CODEX_HOME/config.toml`) and Antigravity CLI (`~/.gemini/antigravity-cli/settings.json`) run cship, run another command, have no status line set, or have no settings file, using the same test as `cship uninstall`. For each host that runs cship it checks that the command resolves to an executable and whether that is the running binary, comparing `--version` when it is another copy. It shows which config file is used (the same discovery as `cship explain`, from the current directory), whether it parses, whether it sets `lines` or `format`, and every key the config schema does not know, with the closest known key as a suggestion, for example `cship.context_bar.widht`, did you mean `width`? The config structs still accept unknown keys. When the layout uses `$cship.usage_limits` or `$cship.account`, it checks that an OAuth token can be found, without printing it. Each line is `ok`, `warn` or `fail` with a one-line fix, the exit code is 1 when a check fails, and no file is written. The `cship explain` hints for missing session data now point to `cship doctor` ([#268](https://github.com/stephenleo/cship/issues/268))
- `cship doctor` now reads Claude Code's project and managed settings as well as the user `settings.json`. From the current directory it walks up to the first directory with `.claude/` (stopping at the home directory) and reads `settings.local.json` and `settings.json` there. It lists each file that sets `statusLine`, says which one Claude Code uses, passes when that one runs cship, and warns when it runs another command and overrides a cship entry. Managed settings are only reported. A `statusLine` set only in a project's settings is no longer counted as missing, and when another file overrides a cship entry the failure points to that warning instead of the installer ([#275](https://github.com/stephenleo/cship/issues/275))
- Added a native `$cship.git_branch` module that shows the git branch of the session's directory without Starship. It reads `workspace.current_dir` (or `cwd`), walks up to the first `.git` and reads `HEAD`, following the `gitdir:` line of a `.git` file in worktrees and submodules. It never runs `git` or writes a file. A detached HEAD shows the first 7 characters of the commit hash through `detached_format`, and outside a repository the module renders nothing. `[cship.git_branch]` takes `disabled`, `style` (default `bold purple`), `symbol` (default `⎇ `), `format` (default `[$symbol$branch]($style)`), `detached_format`, `truncation_length` and `truncation_symbol`, the same names as Starship's `[git_branch]`. In the browser playground it renders nothing ([#274](https://github.com/stephenleo/cship/issues/274))

### Changed
- The end-to-end tests in `tests/cli.rs` are now split into one file per area (`tests/render.rs`, `tests/doctor.rs`, `tests/uninstall.rs`, `tests/share.rs` and others), with the shared helpers such as `cship()`, `write_in` and the doctor and uninstall runners in `tests/common/mod.rs`. The tests themselves are unchanged and the test count is the same. `CONTRIBUTING.md` lists which file covers which area, and a new native module's end-to-end tests go in `tests/render.rs` ([#283](https://github.com/stephenleo/cship/issues/283))
- CI now measures the render time of the release binary on ubuntu and fails when the median goes over the 10 ms budget the README states. The new `tests/render_budget.rs` test, run with `cargo test --release --test render_budget -- --ignored --nocapture`, spawns the binary 250 times (after 20 warm-up runs) with `tests/fixtures/sample_input_full.json` on stdin and a config that uses every native module that needs no network, keychain or other program, then again with `$cship.git_branch` added and the session in a temporary git repository. It checks the output of each case and prints the median, p90, p95 and max. Its own `HOME` and config directories keep it away from your config and credentials. The README now quotes the measured median, 1.8 ms on a 4-vCPU Intel Xeon Linux VM ([#282](https://github.com/stephenleo/cship/issues/282))

### Fixed
- `cship uninstall` now also removes the cship `statusLine` from `settings.json` in `CLAUDE_CONFIG_DIR` when it is set, as well as from `~/.claude/settings.json`. Before, a `statusLine` added there by `/cship:setup` was left behind and kept calling the removed binary. A relative or symlinked `CLAUDE_CONFIG_DIR` that names `~/.claude` itself is cleaned once. Re-running `install.sh` or `install.ps1` to upgrade still leaves the `CLAUDE_CONFIG_DIR` settings as they are

## [3.0.0] - 2026-12-27

### Added
- Added Oh My Posh prompt passthrough. The new `$omp_prompt` token renders your [Oh My Posh](https://ohmyposh.dev) prompt inside a cship line, the way `$starship_prompt` does for Starship. cship runs `oh-my-posh print primary --shell=generic` in the session's directory with the `CSHIP_*` variables set, and caches the result for 5 seconds per session. The output is flattened to one row: the console title and other OSC sequences (except hyperlinks) are removed, and the last line of a multi-line prompt, which holds the prompt symbol, is dropped. `[cship.omp_prompt]` takes `disabled`, `config` (the theme passed as `--config`; falls back to `$POSH_THEME`) and `keep_input_line`. Without `oh-my-posh` on `PATH` the token renders nothing, and in the browser playground it always renders nothing ([#183](https://github.com/stephenleo/cship/issues/183))
- Added a [playground](https://cship.dev/playground) to cship.dev that renders a config in the browser with cship compiled to WebAssembly. Pick a preset or edit the TOML, choose a sample session, and see the statusline with its colors. **Copy link** stores the config and the chosen session in the URL fragment, so a link opens the same setup without a server. Usage limits come only from the session JSON, and Starship passthrough and other modules that run a subprocess or read local files render nothing in the browser. The native binary is unchanged; the new `wasm/` crate and `cship::playground::render` share its render path, and CI now builds the wasm target on every pull request ([#252](https://github.com/stephenleo/cship/issues/252))
- Added a Nix flake, so `nix run github:stephenleo/cship` runs cship and `nix profile install github:stephenleo/cship` installs it. The flake builds cship from source with the test suite for x86_64 and aarch64 Linux and aarch64 macOS, and has a dev shell with the Rust toolchain and Node.js for the docs. x86_64 macOS is left out because current nixpkgs no longer supports it. CI now runs `nix flake check` and `nix build` on Linux ([#253](https://github.com/stephenleo/cship/issues/253))
- Added a **Try in playground** link under the TOML examples on cship.dev. It opens the [playground](https://cship.dev/playground) with that config loaded, so an example can be rendered and edited without installing cship. A block that is only a module table, such as `[cship.model]`, opens with a `lines` row for its modules added so it renders, and a block with nothing the browser can render (only `$cship.account`, `$cship.compactions` or Starship modules) gets no link. The links are made at build time and use the same base64url encoding as the playground's **Copy link**, from one shared module. `npm test` in `docs/` now checks the links, and CI runs it ([#258](https://github.com/stephenleo/cship/issues/258))
- Added support for Google's Antigravity CLI (`agy`), which runs a Claude Code style `statusLine` command from `~/.gemini/antigravity-cli/settings.json`. cship detects it from `"product": "antigravity"` in the session JSON and reads agy's own field names: `model.effort` for `$cship.effort` and `cost.total_usd` for `$cship.cost`, used only when the Claude Code field is absent. `$cship.usage_limits` shows agy's quota, mapping the `gemini-5h` and `gemini-weekly` buckets (`3p-5h` and `3p-weekly` for Claude or GPT models run through agy) onto the 5h and 7d windows, with a `remaining_fraction` of 0.25 shown as 75% used. As under Codex, `usage_limits` and `account` skip the Claude login there, so Claude's limits and account never show inside agy. `$cship.compactions` counts the transcript's `CHECKPOINT` steps; agy records no trigger, so `.auto` and `.manual` render nothing. `install.sh` and `install.ps1` offer Antigravity CLI in their agent menu when `~/.gemini/antigravity-cli` exists, and the docs have a new [Antigravity CLI](https://cship.dev/antigravity) page. Claude Code sessions render as before ([#260](https://github.com/stephenleo/cship/issues/260))
- Added a Homebrew formula at `Formula/cship.rb`. Tap the repo with `brew tap stephenleo/cship https://github.com/stephenleo/cship`, then `brew install stephenleo/cship/cship` installs the prebuilt release binary for macOS (arm64, x86_64) or Linux (x86_64, aarch64). After each release, the Release workflow runs `scripts/update-homebrew-formula.sh`, which downloads the published binaries, writes the new release tag and sha256 checksums into the formula, and opens a pull request against `main` with the change. The script can also be run by hand ([#257](https://github.com/stephenleo/cship/issues/257))

### Changed
- The crate's documentation link on crates.io now opens the [configuration reference](https://cship.dev/configuration), while the homepage link stays at the site root. This also clears Cargo's warning that `package.homepage` is redundant with `package.documentation` ([#269](https://github.com/stephenleo/cship/issues/269))

### Fixed
- On macOS, the OAuth token is now read from the Keychain item stored under your login name (`security find-generic-password -a "$USER"`) before falling back to the service name alone. A keychain can hold a second `Claude Code-credentials` item, for example one with the account `unknown`, which `security` returned first, so `usage_limits` and `account` showed a malformed-credential error while Claude Code itself was signed in ([#266](https://github.com/stephenleo/cship/issues/266))
- `cship-desktop` now counts the context percentage against the auto-compact window, like the terminal statusline and the app's own context meter, instead of the model's full window. With auto-compact off it still uses the full window
- `cship-desktop` no longer shows the old token count next to 0% between a compaction and the next response
- `cship uninstall` now also removes cship from Codex and Antigravity CLI, which the installers set up as well. In `$CODEX_HOME/config.toml` (default `~/.codex/config.toml`) it removes the `[mcp_servers.cship]` server and `tui.status_line_provider` that `cship codex-setup` added, keeping comments and formatting; the `features.tui_extensions_statusline` flag and other settings stay. It removes the `statusLine` entry from `~/.gemini/antigravity-cli/settings.json` the same way as from `~/.claude/settings.json`. A `statusLine` or Codex entry is now removed only when it runs cship (`cship`, or a path ending in `cship` or `cship.exe`, with or without arguments), so a status line set up for another tool is kept, and uninstall prints that it was kept. Every file it changes is first backed up next to itself as `<name>.cship-backup-<timestamp>`, is replaced in one step so it is never left half-written, and keeps its permissions, and a symlinked file stays a symlink ([#264](https://github.com/stephenleo/cship/issues/264))
- `$fill` no longer counts the contents of OSC sequences, such as the target of an OSC 8 hyperlink in passthrough output, as visible text, so lines with hyperlinks are no longer cut short. `cship explain` also drops OSC sequences from the values it shows

## [2.2.0] - 2026-12-20

### Added
- Added the `cship-desktop` plugin to the marketplace (`/plugin install cship-desktop@cship`): a Claude Code mod that draws your cship output as a band above the prompt where there is no terminal status line, such as the Claude Desktop Code tab. It passes the session's model, effort, context window, cost and transcript to `cship` the way a `statusLine` command gets them, so the same config applies. Nerd Font icons are left out, since the apps' fonts draw them as boxes. In a terminal it draws nothing and doesn't run `cship`
- `cargo binstall cship` now installs the prebuilt binary from the GitHub release instead of building from source, through `[package.metadata.binstall]` in `Cargo.toml` ([#248](https://github.com/stephenleo/cship/issues/248))
- Added a [Share your statusline](https://github.com/stephenleo/cship/issues/new?template=showcase.yml) form for showing off your setup, linked from the showcase page and the README. New bug report and feature request forms ask for the details we need, such as `cship --version` and `cship explain` output, and pull requests now start from a checklist ([#249](https://github.com/stephenleo/cship/issues/249))

### Changed
- The per-model `usage_limits` tokens (`$cship.usage_limits.opus`, `.sonnet`, `.cowork`, `.oauth_apps`, `.fable` and `.model.<key>`) are now colored by their own percentage, like `session` and `weekly`, instead of by `max(5h, 7d)`. A Fable limit at 95% now turns red while the 5h and 7d windows are low, and an idle Opus limit no longer turns red because the 5h window is high. When both the 5h and 7d windows read 0% or are absent (Enterprise accounts, or an account between windows), these tokens no longer take their color from the extra usage percentage. `$cship.usage_limits`, the per-model breakdown and `extra_usage` keep `max(5h, 7d)`, falling back to extra usage ([#241](https://github.com/stephenleo/cship/issues/241))
- Updated the Codex docs for Codex's stable custom status line. Codex `rust-v0.178.0` turns custom status lines on by default, so the docs no longer call them experimental and keep the `/experimental` step only for older releases. The read budget notes now describe the 5-second read timeout and two retries that Codex `rust-v0.175.0` added, and the [openai/codex#62629](https://github.com/openai/codex/issues/62629) known issue now applies only to releases before 0.175.0. cship keeps its 800 ms render deadline, which still fits the 1-second limit of older releases and keeps the footer in step with Codex's one-second refresh. The `cship codex-setup` warning for a `tui_extensions_statusline` flag that is not `true` now says to set it to `true` instead of pointing at `/experimental`, where newer Codex no longer lists the setting ([#247](https://github.com/stephenleo/cship/issues/247))

## [2.1.0] - 2026-12-13

### Added
- Added `$cship.usage_limits.fable`, which shows the Fable weekly limit that the usage API reports in its `limits` list, with a `fable_format` option (placeholders `{pct}`, `{remaining}`, `{reset}`, `{reset_at}`, `{pace}`; default `"fable {pct}%"`). cship reads every model-scoped weekly entry in that list, so any such limit can be shown with `$cship.usage_limits.model.<name>` (the display name in lowercase, spaces and dots as `_`) and formatted through the new `model_formats` table. These limits also join the per-model breakdown. Like `opus` and `sonnet`, the token renders nothing when the account has no such limit, and under `stdin_only`, Codex or a third-party provider. Unknown entry kinds, entries without a model scope, and a missing or `null` `limits` list are ignored without affecting the rest of the response ([#235](https://github.com/stephenleo/cship/issues/235))
- Added a `compactions` module that counts the context compactions in the current session from the transcript at `transcript_path`, by unique `uuid` of each `compact_boundary` entry. `$cship.compactions` renders the total through `format` with `{total}`, `{auto}` and `{manual}` placeholders (default `↻ 2`), and `$cship.compactions.auto` / `$cship.compactions.manual` render one count each. It supports `symbol`, `style` and warn/critical thresholds, and stays hidden until the first compaction unless `show_zero = true` ([#236](https://github.com/stephenleo/cship/issues/236))
- cship can now be installed from inside Claude Code through its plugin marketplace: `/plugin marketplace add stephenleo/cship`, `/plugin install cship@cship`, then `/cship:setup`. The setup skill runs the official installer for your OS only after you confirm, adds the cship `statusLine` to `settings.json` (respecting `CLAUDE_CONFIG_DIR`) only when none is set, and runs `cship explain` to confirm. CI now validates the marketplace and plugin manifests ([#229](https://github.com/stephenleo/cship/issues/229))
- Added a `cship preset` subcommand with eight built-in configs: `default` (the installer's starter config) plus `hero`, `minimal`, `git-aware`, `cost-guardian`, `material-hex`, `tokyo-night` and `nerd-fonts` from the showcase. `cship preset --list` names them with a one-line description, `cship preset <name>` prints one, and `-o/--output <path>` writes it to a file, refusing to replace an existing file unless `--force` is given, in which case the old file is backed up to `<path>.cship-backup-<timestamp>` first. `install.sh` and `install.ps1` now write the starter config with `cship preset default -o ~/.config/cship.toml` instead of embedding the TOML, and still keep an existing config. When the downloaded release predates `cship preset`, they fetch `presets/default.toml` from the main branch instead. The showcase lists the preset command for each config (the README for the Hero config), and the Hero entry on the showcase now points to `starship preset catppuccin-powerline` for the complete Starship config instead of a trimmed copy ([#230](https://github.com/stephenleo/cship/issues/230))
- Added `{pct}`, `{used}` and `{size}` placeholders to the `format` of `[cship.context_window.used_tokens]`, so the token count can render without the mixed denominators Claude Code 2.1.336+ produces (`used_percentage` counts against the auto-compact window, `context_window_size` is the full model window). For example, `format = "{used}k"` renders `181k`. A placeholder-only format keeps the threshold styling; with no `format` the output is unchanged ([#223](https://github.com/stephenleo/cship/issues/223))

### Fixed
- `install.ps1` no longer replaces an existing `statusLine` in `settings.json`; like `install.sh`, it leaves one the user already set and says so.
- `context_bar` `filled_text` now has control characters removed (warn-once), so a value such as `"\x1b[1mAB"` can no longer emit a half-revealed escape sequence or a line break. A zero-width character at the start is dropped instead of taking an invisible slot, and the track is padded by display width (with a space when a wide `empty_char` doesn't divide it evenly), so the bar keeps a constant width as it fills ([#221](https://github.com/stephenleo/cship/pull/221))
- `context_bar` `full_at` must be a finite number above 0: `inf` no longer gives a bar that never fills, and `nan` is ignored instead of being misreported. A value above 100 is kept with a warn-once diagnostic that the bar can't fill ([#221](https://github.com/stephenleo/cship/pull/221))
- A blank `filled_style` / `track_style` on `context_bar` now counts as unset, so it can no longer turn off the threshold colour, and a warn-once diagnostic fires when `format` uses `$style` while part styles are set (it renders empty). The docs now state that a style written in `format` stops where `$value` starts, and that part styles don't apply without context data ([#221](https://github.com/stephenleo/cship/pull/221))
- `usage_limits` no longer shows the logged-in account's OAuth quota (5h/7d, per-model or extra usage) in sessions that run on a third-party API provider. When `CLAUDE_CODE_USE_BEDROCK`, `CLAUDE_CODE_USE_VERTEX` or `CLAUDE_CODE_USE_FOUNDRY` is set to a truthy value, cship skips the OAuth usage API and uses only the session's stdin `rate_limits`, so the module hides there and keeps working in regular subscription sessions with the same config ([#199](https://github.com/stephenleo/cship/issues/199))
- `account` no longer shows the logged-in subscription's account in sessions that run on Amazon Bedrock, Google Vertex AI or Microsoft Foundry. With `CLAUDE_CODE_USE_BEDROCK`, `CLAUDE_CODE_USE_VERTEX` or `CLAUDE_CODE_USE_FOUNDRY` set to a truthy value, the module skips the OAuth credential and renders nothing, and `cship explain` names the provider as the reason ([#234](https://github.com/stephenleo/cship/issues/234))

## [2.0.1] - 2026-12-09

### Changed
- Reworked the installer (`install.sh` / `install.ps1`) output into cleaner, grouped sections, with an interactive checkbox menu to pick which agents (Claude Code, Codex) to configure. The `cship explain` preview at the end of install is gone; the Done step now suggests how to check your setup.
- `cship codex-setup` now warns when `mcp_servers.cship` in Codex's `config.toml` points at a different cship binary.

## [2.0.0] - 2026-12-09

### Added
- Added experimental Codex CLI support via a new `cship codex-mcp` subcommand. Codex's custom status line (behind its experimental flag, first shipped in `rust-v0.171.0`) polls a stdio MCP server instead of piping JSON to a command, so cship now serves that protocol: it maps the Codex thread snapshot (model, reasoning level, cwd, context usage, tokens, cost, 5h/7d rate limits) onto the existing context, renders the configured lines unchanged, and converts the ANSI output into Codex's UI tree. Segment background colors (e.g. powerline fills) render as Codex rows; multi-line configs render as multiple footer lines, with backgrounds only on Codex 0.174.0+; `$fill` renders as a single space because Codex 0.171.0 cannot right-align. Renders that overrun Codex's 1-second read budget return the last good footer instead of erroring, a render hung for over 10 seconds is abandoned so the footer recovers, and a malformed snapshot field blanks only the modules that read it. Repeated warnings are logged once rather than on every poll. The Anthropic OAuth lookups in `usage_limits` and `account` are skipped under Codex. A new `cship codex-setup` subcommand merges the provider settings into Codex's `config.toml` (only keys not already set, comments preserved, backup first), and `install.sh` / `install.ps1` now detect Claude Code and Codex and ask which to configure. All Codex-specific code lives in `src/codex/`. See [cship.dev/codex](https://cship.dev/codex) (issue [#184](https://github.com/stephenleo/cship/issues/184))
- Added `filled_text` to `cship.context_bar`, which fills the bar with successive characters of a string instead of repeating `filled_char`, so the bar can spell out a word or phrase as the context window fills (`CONTEXT░░░░░░░ 50%`). The bar is as wide as the text; zero-width characters such as combining accents join the character before them, and the track keeps the text's display width, so with a single-column `empty_char` wide characters don't make the bar grow as it fills. A `filled_text` with no visible characters is ignored with a warn-once diagnostic.
- Added `full_at` to `cship.context_bar`, the percentage at which the bar is drawn full (default `100`). Claude Code auto-compacts before the context window reaches 100%, so a bar scaled to 100% never completes; set `full_at` to your auto-compact point to fill it in time. Thresholds still compare the real percentage, and a `full_at` at or below 0 is ignored with a warn-once diagnostic.
- Added `filled_style` and `track_style` to `cship.context_bar`, which style the filled slots and the track on their own instead of sharing one style with the percentage. The threshold style then covers only the percentage, and each unset part style falls back to it. With neither set, the bar renders exactly as before.
- Added `stdin_only` to `cship.usage_limits`: when `true`, the module renders only the 5h/7d values from Claude Code's session JSON and never reads the OAuth credential or calls the usage API; per-model and extra-usage values render nothing ([#219](https://github.com/stephenleo/cship/pull/219))

### Fixed
- `account` and `usage_limits` now read the credential of the session's `CLAUDE_CONFIG_DIR` (file on Linux/Windows, suffixed Keychain item on macOS) instead of always the default one, so second-account sessions show the right account and usage. `CLAUDE_CONFIG_DIR` is NFC-normalised before use ([#211](https://github.com/stephenleo/cship/pull/211), [#214](https://github.com/stephenleo/cship/pull/214), [#218](https://github.com/stephenleo/cship/pull/218))
- `usage_limits` hides the 5h or 7d window for accounts that have no such limit instead of rendering a placeholder `5h 0% (?)`, still shows an API-reported window that stdin omits, and logs hidden windows (`debug`) separately from a missing API key (`warn`) ([#212](https://github.com/stephenleo/cship/pull/212), [#215](https://github.com/stephenleo/cship/pull/215), [#216](https://github.com/stephenleo/cship/pull/216), [#220](https://github.com/stephenleo/cship/pull/220))
- `usage_limits` shares one OAuth fetch schedule across cship processes, with typed fetch outcomes, `Retry-After` handling and a `User-Agent` header, so concurrent sessions no longer hammer the usage API or trip rate limits ([#208](https://github.com/stephenleo/cship/pull/208), [#217](https://github.com/stephenleo/cship/pull/217))

## [1.8.3] - 2026-09-06

### Fixed
- Fixed two test-suite race conditions that made CI intermittently red. The `CSHIP_ACCOUNT` error-hint tests mutated the same process-global env var from parallel worker threads and were merged into one sequential test; `test_render_passthrough_returns_none_for_nonexistent_module` resolved `starship` from `PATH` without holding `PATH_MUTEX`, so sibling tests pointing `PATH` at mock `starship` scripts could make it observe real output ([#206](https://github.com/stephenleo/cship/pull/206))

## [1.8.2] - 2026-09-06

### Added
- Added `$cship.usage_limits.session` and `$cship.usage_limits.weekly` tokens (aliases `.five_hour` / `.seven_day`) that render a single standard window colored by that window's own utilization, rather than `max(5h, 7d)` as `$cship.usage_limits` does, so the session and weekly limits can live on separate lines and escalate independently. Each per-window format string also accepts a `{bar}` placeholder with `bar_width` / `bar_filled_char` / `bar_empty_char` config, mirroring `context_bar` ([#202](https://github.com/stephenleo/cship/pull/202))
- Added the `CSHIP_ACCOUNT` environment variable as a higher-priority account source: a compact JSON payload matching the account profile shape. Multi-account launchers that inject a per-session OAuth token can pass the resolved identity here instead of relying on the keychain path, which reports the last interactive login. Falls back to the keychain/OAuth path when the variable is absent or malformed. Non-secret identity only; never a token ([#201](https://github.com/stephenleo/cship/pull/201))

### Fixed
- `cship explain` now checks `CSHIP_ACCOUNT` first in the `account` hint, so a set-but-unparseable value is reported as the cause instead of the misleading "no credential found" / re-authenticate hint. A set-but-empty `CSHIP_ACCOUNT` now warns instead of failing silently ([#204](https://github.com/stephenleo/cship/pull/204))

## [1.8.1] - 2026-08-04

### Added
- Published a JSON Schema for the `[cship]` config section at [https://cship.dev/config-schema.json](https://cship.dev/config-schema.json), giving editors autocomplete and validation for `cship.toml` / `starship.toml` via `"$schema" = 'https://cship.dev/config-schema.json'`. A `cship config-schema` subcommand emits the same schema locally ([#197](https://github.com/stephenleo/cship/pull/197), issue [#196](https://github.com/stephenleo/cship/issues/196))
- Added the `family_style` map to `cship.model`, so model families cship does not hardcode (e.g. Fable) can be styled through config alone. Matching is case-insensitive, the longest matching key wins on overlap, and empty keys are ignored with a warn-once diagnostic. The legacy `haiku_style` / `sonnet_style` / `opus_style` entries still take priority ([#195](https://github.com/stephenleo/cship/pull/195))
- Added the `$fill` layout token (`[cship.fill]`), mirroring Starship's `fill` module: it expands to fill the remaining width and right-aligns following content, with multiple `$fill` on a line splitting the space evenly. Configurable `symbol` / `style` / `disabled`. Because Claude Code does not expose the terminal width to statusline commands ([claude-code#22115](https://github.com/anthropics/claude-code/issues/22115)), width is recovered best-effort by reading the controlling terminal of an ancestor process on macOS/Linux, with a `[cship] width` → `80` fallback (and a `[cship] width_offset`, default 3, for the reserved margin). Windows and the web/desktop apps use the fallback.

## [1.8.0] - 2026-06-29

### Security
- Strip terminal control characters (ESC, BEL, C0/C1, DEL) from untrusted Claude Code session JSON fields at ingest, closing an escape-sequence injection vector (CWE-150) where a malicious directory or model name could spoof the terminal title, reposition the cursor, or write the clipboard via OSC 52. Legitimate values are unaffected; only control bytes are removed ([#191](https://github.com/stephenleo/cship/pull/191))

### Changed
- **Breaking:** `$cship.cost.total_duration_ms` and `$cship.cost.total_api_duration_ms` now render human-readable durations (`45s`, `1m30s`, `2h15m30s`, or `750ms` for sub-second values) instead of raw milliseconds. If your config has `format = "[$value ms]($style)"`, drop the literal ` ms` — `$value` is no longer in milliseconds. Threshold configs (`warn_threshold = 30000.0`) keep working unchanged because comparisons still operate on raw milliseconds (issue #162).

### Added
- Added the `{reset_at}` placeholder to `cship.usage_limits` (five-hour, seven-day, and per-model formats), rendering the absolute local clock time a window resets (`7:42 PM`, or `Mon 9:00 AM` when not today) alongside the existing relative `{reset}`. Mirrors `{reset}`'s handling of unknown/past resets (`?` / `now`) ([@jasonhumphrey](https://github.com/jasonhumphrey), [#192](https://github.com/stephenleo/cship/pull/192))
- Added the `cship.effort` module (`$cship.effort` / `$cship.effort.level`), which displays the session's reasoning effort level (`low`/`medium`/`high`/`xhigh`/`max`) and reflects mid-session `/effort` changes. Supports per-level styling via `low_style` / `medium_style` / `high_style` / `xhigh_style` / `max_style`, each falling back to `style`. Renders nothing when the active model does not support the effort parameter ([#187](https://github.com/stephenleo/cship/issues/187))
- `$cship.cost.total_duration` and `$cship.cost.total_api_duration` are accepted aliases for the `_ms` versions, in both format-string variables and TOML config keys. Use whichever spelling reads better in your config — they resolve to the same field (issue #162).
- `cship.account` module for displaying the currently authenticated Anthropic account (work vs personal) — sources organization and account info from the `/api/oauth/profile` endpoint, with opt-in label mapping so org names can be replaced with user-defined labels (e.g. `"Fulcrum Genomics" = "work"`). Supports format string placeholders: `{label}`, `{organization}`, `{display_name}`, `{email}`, `{tier}`, `{type}`. Cached for 24 hours (configurable via `ttl`). ([@nh13](https://github.com/nh13), [#153](https://github.com/stephenleo/cship/pull/153))

### Fixed
- `cship.account` HTTP fetch timeout lowered from 5s to 1500ms so it always completes inside the 2s `recv_timeout` window in `fetch_with_timeout`; previously a slow profile fetch was reported as timed out while the spawned thread (holding the OAuth token) kept running
- `cship explain cship.account` now prints account-specific remediation (no credential / expired-or-unreachable / malformed credential) instead of the generic "module returned no value" fallback

### Docs
- Documented the `cship.account` module in the README module table, configuration guide, and FAQ (setup, label mapping, and `cship explain` diagnostics)

## [1.7.1] - 2026-05-12

### Changed
- Updated crate description, README hero tagline, and docs site hero to a single shared line: "A beautiful, fully customizable statusline for Claude Code — Starship-style TOML config, themeable colours, Nerd Font glyphs, and tunable cost/context/usage thresholds."

### Fixed
- `cship.context_bar` now renders with a space between the bar and the percentage for better readability ([@ikhurramraza](https://github.com/ikhurramraza), [#179](https://github.com/stephenleo/cship/pull/179))

### Docs
- Restructured the README and docs showcase: centered the README title/badges/tagline/hero image, dropped the redundant "Full Starship Prompt" example, folded its content into the Hero showcase, and labelled the example with both `~/.config/cship.toml` and a trimmed `~/.config/starship.toml` (Catppuccin Powerline preset)
- Refreshed example screenshots

## [1.7.0] - 2026-05-10

### Added
- Added per-family `haiku_style`, `sonnet_style`, and `opus_style` fields to `cship.model`, so each Claude family can be coloured independently while still falling back to `style` when a family field is unset ([@aerickson](https://github.com/aerickson), [#172](https://github.com/stephenleo/cship/pull/172))
- Added Claude Enterprise support to `cship.usage_limits`: when the OAuth API returns no 5h/7d signal, `cship` now renders the `extra_usage` section on its own and falls back to `extra_usage_utilization` for `warn_threshold` / `critical_threshold` evaluation ([@jessedobbelaere](https://github.com/jessedobbelaere), [#174](https://github.com/stephenleo/cship/pull/174))
- `cship explain` now distinguishes Enterprise-without-credits from a fetch failure, and prints a dedicated hint for per-model sub-tokens on Enterprise ([@jessedobbelaere](https://github.com/jessedobbelaere), [#174](https://github.com/stephenleo/cship/pull/174))

### Fixed
- `cship.usage_limits` no longer crashes when the OAuth API returns `null` for `five_hour` or `seven_day` (the shape Enterprise accounts return) ([@jessedobbelaere](https://github.com/jessedobbelaere), [#174](https://github.com/stephenleo/cship/pull/174))
- `extra_usage` amounts now render in whole units, and `{active}` resolves correctly on Enterprise ([@jessedobbelaere](https://github.com/jessedobbelaere), [#174](https://github.com/stephenleo/cship/pull/174))

### Changed
- Updated all GitHub Actions to their latest majors (Node 24) ([#175](https://github.com/stephenleo/cship/pull/175))

### Docs
- Documented Claude Enterprise behaviour for `usage_limits` in the configuration guide and FAQ ([#174](https://github.com/stephenleo/cship/pull/174))

## [1.6.0] - 2026-05-03

### Added
- Added `filled_char` and `empty_char` config to `cship.context_bar` for fully customizable progress-bar glyphs ([@HotThoughts](https://github.com/HotThoughts), [#155](https://github.com/stephenleo/cship/pull/155))
- Added `extra_usage_format` and per-model format fields to `cship.usage_limits`, with pace tracking, an active-window indicator, and sub-field renderers for the new fields parsed from the OAuth API ([@nh13](https://github.com/nh13), [#152](https://github.com/stephenleo/cship/pull/152))
- Added `currency_symbol` and `conversion_rate` config to `cship.cost` so the displayed amount can be expressed in any currency ([@sephml](https://github.com/sephml), [#165](https://github.com/stephenleo/cship/pull/165))

### Changed
- `cship.cost` thresholds (`warn_threshold`, `critical_threshold`) are now evaluated against the converted display value (`total_cost_usd × conversion_rate`) instead of raw USD, so they live in the same currency as the displayed amount. Users with both thresholds and a non-`1.0` `conversion_rate` should restate their thresholds in the display currency ([#167](https://github.com/stephenleo/cship/pull/167))

### Fixed
- Brought the Windows PowerShell installer to parity with the macOS/Linux installer, and stopped emitting a UTF-8 BOM when writing `cship.toml` / `settings.json` (BOM was rejected by the Rust `toml` parser) ([@sephml](https://github.com/sephml), [#160](https://github.com/stephenleo/cship/pull/160))
- `passthrough` now strips `$line_break` and `$character` from `$starship_prompt` output so an embedded Starship prompt renders cleanly inside a cship layout ([#163](https://github.com/stephenleo/cship/pull/163))
- Addressed code-review follow-ups for the `usage_limits` rewrite ([#169](https://github.com/stephenleo/cship/pull/169))

### Docs
- Unified agent instructions into a single `CLAUDE.md` source ([#168](https://github.com/stephenleo/cship/pull/168))

## [1.5.1] - 2026-04-20

### Fixed
- Fixed `$cship.version` to display the installed cship binary version instead of the Claude Code CLI version — now uses compile-time `CARGO_PKG_VERSION`, ensuring the statusline reflects the actual installed binary version

### Added
- Added `-v` / `--version` CLI flags to print the cship binary version

## [1.5.0] - 2026-04-19

### Fixed
- Fixed `install.sh` failing in non-interactive environments (Docker `RUN`, CI pipelines) — the installer no longer opens `/dev/tty` when no terminal is available, instead printing skip messages for optional dependencies

### Added
- Added `--yes` / `-y` flag to `install.sh` to auto-install all optional dependencies (Starship, `libsecret-tools` on Linux) without prompting

## [1.4.2] - 2026-04-19

### Added
- Added `cship.peak_usage` module — shows a configurable peak-time indicator during Anthropic's high-load hours (Mon–Fri 07:00–17:00 US Pacific by default), with zero new dependencies ([@timoklein](https://github.com/timoklein))

### Fixed
- Fixed upgrade via re-running the install script — now runs `cship uninstall` first to remove stale binaries from all locations (e.g. `~/.cargo/bin`) before installing the latest release
- Fixed clippy warnings in `explain.rs` and `cli.rs` tests ([@nh13](https://github.com/nh13))

## [1.4.1] - 2026-03-28

### Added
- Added Windows support — native builds for x86_64 and arm64, PowerShell installer/uninstaller, and Windows docs ([@tkm3d1a](https://github.com/tkm3d1a))
- Added `context_window.used_tokens` module ([@0xRaduan](https://github.com/0xRaduan))
- Added `{remaining}` placeholder to usage limits format strings ([@tkm3d1a](https://github.com/tkm3d1a))
- Added ability to read `rate_limits` from Claude Code stdin before falling back to the OAuth API ([@0xRaduan](https://github.com/0xRaduan))

### Fixed
- Fixed context bar showing blank at the start of a fresh session — now renders an empty 0% bar
- Fixed token counts being truncated instead of rounded in display
- Fixed crash when stdin contains partial rate_limits data

### Changed
- Updated PowerShell installer URL to `cship.dev` domain

## [1.3.0] - 2026-03-14

### Added
- Added `$starship_prompt` token to format strings — embed your full Starship prompt inside a cship layout

## [1.2.0] - 2026-03-14

### Added
- Added configurable cache TTL for usage limits — set `ttl` in `[cship.usage_limits]` to control how long API results are cached ([@RedesignedRobot](https://github.com/RedesignedRobot))

## [1.1.2] - 2026-03-13

### Added
- VitePress documentation site deployed to GitHub Pages (`cship.dev`)
- Hero GIF and annotated hero image in README

## [1.1.1] - 2026-03-12

### Fixed
- Minor documentation and workflow fixes

## [1.1.0] - 2026-03-11

### Added
- `warn_threshold` / `critical_threshold` support on `cost` subfields
- `warn_threshold` / `critical_threshold` support on `context_window` subfields
- `invert_threshold` on `context_window.remaining_percentage` to fix inverted threshold semantics
- GitHub badges in README

## [1.0.0] - 2026-03-09

### Added
- Initial stable release
- Native modules: `model`, `cost`, `context_bar`, `context_window`, `vim`, `agent`, `cwd`, `session_id`, `version`, `output_style`, `workspace`, `usage_limits`
- Starship passthrough with 5s session-hashed file cache
- Per-module `format` strings (Starship-compatible syntax)
- `cship explain` subcommand for self-service debug
- `cship uninstall` subcommand
- `curl | bash` installer with Starship and libsecret-tools detection
- GitHub Actions release pipeline (macOS arm64/x86_64, Linux musl arm64/x86_64)
- crates.io publication

## [0.0.1-rc1] - 2026-03-08

### Added
- First release candidate
