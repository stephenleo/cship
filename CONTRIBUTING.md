# Contributing to CShip

Thank you for contributing! This guide explains how to get your changes ready to pass CI.

## Prerequisites

- [Rust toolchain](https://rustup.rs) (stable)

## Running checks before submitting a PR

CI enforces four checks. Run them locally before pushing:

```sh
# 1. Format. CI runs `cargo fmt --all --check`; fix formatting first
cargo fmt --all

# 2. Lint — all Clippy warnings are treated as errors
cargo clippy -- -D warnings

# 3. Tests
cargo test

# 4. Release build
cargo build --release
```

If any of these fail locally, they will fail in CI. Fix them before opening a PR.

CI on ubuntu also checks the render budget: it times 250 renders of the release binary and fails when the median is over 10 ms. Run it locally with `cargo test --release --test render_budget -- --ignored --nocapture`, which prints the median, p90, p95 and max for each case.

## Adding a new module

### BMAD (Recommended)

This project is built with [BMAD](https://github.com/bmad-code-org/BMAD-METHOD).

1. Install BMAD in this repo. `npx bmad-method install`
2. Run `/bmad-quick-dev` with a GitHub issue URL or a description of your change — it guides you from intent through spec, implementation, and review.

### Manual (Not recommended)

See the non-negotiable code patterns in `CLAUDE.md`.

- Create `src/modules/{name}.rs` and update `src/modules/mod.rs`. If the module needs config fields, also add a struct to `src/config.rs`.
- Module signature: `pub fn render(ctx: &Context, cfg: &CshipConfig) -> Option<String>`
- Add the module's end-to-end tests to `tests/render.rs` (see [Where tests go](#where-tests-go)).
- All config structs go in `src/config.rs` with `#[derive(Debug, Deserialize, Default)]` and `pub Option<T>` fields.
- Absent data → explicit `match` + `tracing::warn!` + `None`. Disabled flag → silent `None`. (Exception: `context_bar` renders an empty bar with `tracing::debug!` when context data is absent — this is intentional UX. Likewise `usage_limits` hides the 5h or 7d window with `tracing::debug!` when the account has none (stdin omits it, or the usage API returns `null` for it), since that is a normal plan state. A window key missing from the usage API response, or a window stdin omits while the usage API has a reading for it, still logs `tracing::warn!`. `cycle_mode` returns `None` with `tracing::debug!` when stdin omits `cycle_mode`, since that means the agent is in its default mode, and `git_branch` does the same outside a git repository.)

## Where tests go

Unit tests sit next to the code in `src/`. End-to-end tests run the `cship` binary and live in `tests/`, one file per area:

| File | Covers |
|------|--------|
| `tests/cli_basics.rs` | Exit codes, `--version`, `--config`, `config-schema`, and the `cargo binstall` release metadata |
| `tests/render.rs` | The rendering pipeline and layout (rows, format strings, `$fill`) and the vim, agent, effort, session, workspace and git_branch modules |
| `tests/render_cost_context.rs` | The cost, context window, context bar and compactions modules |
| `tests/usage_limits.rs` | The usage_limits and account modules, including third-party API providers |
| `tests/passthrough.rs` | Starship passthrough, its cache and `CSHIP_*` variables, and `$omp_prompt` |
| `tests/explain.rs` | `cship explain` |
| `tests/doctor.rs` | `cship doctor` |
| `tests/uninstall.rs` | `cship uninstall` |
| `tests/preset.rs` | `cship preset` |
| `tests/share.rs` | `cship share` |
| `tests/codex.rs` | The Codex MCP server and Codex setup |
| `tests/antigravity.rs` | Antigravity CLI (`agy`) input |
| `tests/docs.rs` | Complete docs examples and the playground render entry point |

Shared helpers are in `tests/common/mod.rs`: the `cship()` command builder with its isolated config dir, `write_in`, `read_json`, `doctor_home`, and the `run_doctor*` and `run_uninstall*` runners. Look there before writing a new helper, and move a helper there once a second file needs it. Each test file declares `mod common;`. Tests run from the crate root, so fixtures are read as `tests/fixtures/<name>`.

A new native module's end-to-end tests go in `tests/render.rs`, or in `tests/render_cost_context.rs` or `tests/usage_limits.rs` when the module belongs with those. A new subcommand gets its own `tests/<subcommand>.rs`. Keep each file under about 800 lines, and split it by area when it grows past that.

## Updating documentation

Most documentation lives in `docs/`; `CONTRIBUTING.md` at the repo root mirrors `docs/contributing.md` (see the last bullet). Update the relevant files alongside your code change:

- **New module or config field** — add the config option to `docs/configuration.md`. If the module has non-obvious UX, add a `docs/faq.md` entry too.
- **Removed module or config field** — delete or mark deprecated the corresponding entry in `docs/configuration.md`.
- **Behaviour change** — update any affected section in `docs/configuration.md` or `docs/faq.md`.
- **New showcase or example** — add the `cship.toml` config block to `docs/showcase.md` and place any screenshot or GIF in `docs/examples/`. Each showcase config is also a built-in preset: add it as `presets/<name>.toml` (starting with `# cship preset: <name>` and a one-line `# <description>`), register it in `PRESETS` in `src/preset.rs`, show `cship preset <name> -o ~/.config/cship.toml` above its TOML in `docs/showcase.md`, and add it to the presets table in `docs/configuration.md`. A unit test checks that every `docs/showcase.md` block, and any config block still in `README.md`, matches its preset file.
- **This guide** — `CONTRIBUTING.md` (repo root) and `docs/contributing.md` are kept in sync manually; if you edit either for any reason, update the other to match.

## Building the playground

The [playground](https://cship.dev/playground) runs the renderer compiled to WebAssembly. The `wasm/` crate (`cship-wasm`) wraps `cship::playground::render`, and `wasm/build.sh` writes the module and its JS glue to `docs/.vitepress/wasm/`, which is gitignored and built in CI. Code that needs a subprocess, the network, credentials or the terminal is compiled out or stubbed under `#[cfg(target_arch = "wasm32")]`, so keep new code of that kind behind the same gates. CI builds the wasm target on every pull request. To build and preview it locally you need Node.js 22 or newer (CI uses 24) and the `wasm-bindgen-cli` version pinned in `wasm/Cargo.toml`:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.126 --locked
wasm/build.sh
cd docs && npm ci && npm run docs:dev   # then open /playground
```

Without the wasm build the docs still build, and the playground page says the renderer is missing.

### "Try in playground" links

Every `toml` block in `docs/` that is a cship config (an untitled fence, or one titled with a file name ending in `cship.toml` or `starship.toml`: the blocks the docs TOML test in `src/docs_examples.rs` checks) gets a **Try in playground** link under it. `docs/.vitepress/playground-links.js` adds the link at build time, and it opens `/playground` with the config in the URL fragment. Which config the link opens:

- A block that sets `lines` or `format` in `[cship]` opens exactly as written.
- A fragment-only block, with module tables such as `[cship.model]` and no `lines` or `format`, opens with `lines = ["$cship.model"]` added so it renders. The row has one token per table, in order, and a free-form map such as `[cship.account.labels]` counts as its module. It goes into the block's `[cship]` table, or into a new `[cship]` table above the first table header.
- A block gets no link when nothing in its layout renders in the browser: it has no `$cship.*` token, or only `$cship.account`, `$cship.compactions` and `$cship.git_branch` (see [what the browser can't render](https://cship.dev/playground#limits)). The `"$schema"` example and a lone `[cship.starship_prompt]` table get no link for this reason.

After changing the link code or the docs examples, run `npm test` in `docs/`. It checks this rule on every docs page and, once `wasm/build.sh` has run, that each link renders a non-empty statusline for `tests/fixtures/sample_input_full.json`.

## Regenerating the demo GIF

The animated demo at the top of `README.md` and on the docs home page (`docs/examples/demo.gif`) is recorded with [VHS](https://github.com/charmbracelet/vhs) from `docs/examples/demo.tape`. The tape sources `docs/examples/demo/setup.sh`, which builds a small sandbox project under `/tmp/cship-demo` with three session payloads (normal, warn, critical) and uses the demo config in `docs/examples/demo/`.

You need `vhs` (with its `ttyd` and `ffmpeg` dependencies), [Starship](https://starship.rs), and the JetBrainsMono Nerd Font installed. Then, from the repo root:

```sh
cargo build --release && vhs docs/examples/demo.tape
```

Keep the output under 2 MB, and look through the result for broken glyphs before committing it.

## Opening a PR

1. Make sure all four checks above pass.
2. Describe what your change does and why in the PR description.
3. Reference any related issues with `Closes #<issue-number>`.
