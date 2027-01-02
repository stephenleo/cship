# Configuration Reference

CShip is configured via a TOML file. The config discovery order is:

1. `--config <path>` flag (if provided)
2. `cship.toml` found walking up from the workspace directory
3. `starship.toml` found walking up from the workspace directory
4. `~/.config/cship.toml` (global)
5. `~/.config/starship.toml` (global)
6. Built-in defaults (no config required)

The recommended file is `~/.config/cship.toml`.

## Editor Schema

Add a `$schema` key to get autocomplete and validation for the `[cship]` section in editors that support JSON Schema for TOML (e.g. VS Code's [Even Better TOML](https://marketplace.visualstudio.com/items?itemName=tamasfe.even-better-toml)):

```toml
"$schema" = 'https://cship.dev/config-schema.json'
```

Run `cship config-schema` to print the same schema locally.

## Presets

cship ships complete configs you can start from. `default` is the starter config the installers write; the others are the configs on the [Showcase](/showcase) page. `cship preset` needs cship 2.1.0 or later; check with `cship --version`.

```sh
cship preset --list                                # names and one-line descriptions
cship preset tokyo-night                           # print a preset to the terminal
cship preset tokyo-night -o ~/.config/cship.toml   # write it to a file
cship preset --preview                             # render every preset in your terminal
cship preset tokyo-night --preview                 # render one
```

| Preset | Description |
|--------|-------------|
| `default` | Installer starter: Starship directory, git and runtimes on top; model, cost, context bar and usage limits below. |
| `hero` | Starship prompt on top; model, effort, cost, context bar, usage limits and peak hours below. |
| `minimal` | One row: model, cost and context bar with named-colour thresholds. |
| `git-aware` | Two rows: Starship directory and git status on top, Claude session below, coloured per model family. |
| `cost-guardian` | Cost in GBP, lines changed, usage limits and a peak-hours indicator, escalating as budgets fill. |
| `material-hex` | Hex-only Material palette with a dotted context bar and usage limits. |
| `tokyo-night` | Three rows in the Tokyo Night palette: Starship runtimes and git, model and agent, then budgets. |
| `nerd-fonts` | Nerd Font icons with a 7-day per-model usage breakdown. |

| Option | Description |
|--------|-------------|
| `-l`, `--list` | List the presets instead of printing one. |
| `--preview` | Render the named preset, or every preset without a name, with the sample session `cship explain` embeds, under its name and description (newer than cship 3.0.0). Usage limits and the account stay empty: no credential is read and no usage API is called. Starship and Oh My Posh run in the current directory when they are on `PATH`; when one is missing, a line under the preset names it. Cannot be combined with `--output` or `--list`. |
| `-o`, `--output <PATH>` | Write the preset to `PATH` instead of printing it. Missing parent directories are created. |
| `--force` | With `--output`, replace an existing file. The old file is first copied to `<PATH>.cship-backup-<unix-timestamp>`, with a `-1`, `-2`, ... suffix if that name is taken, so an earlier backup is never overwritten. If `PATH` is a symlink, the file it points to is replaced and the link is kept. Without `--force`, an existing file is left unchanged and the command exits with status 1. |

Presets that use Starship modules (`$directory`, `$git_branch`, `$starship_prompt` and so on) need [Starship](https://starship.rs) installed for those parts to render. No preset uses `$omp_prompt`. `nerd-fonts` and `hero` use Nerd Font glyphs.

The [Playground](/playground) renders any preset, or your own edits of it, in the browser.

## Layout

The `[cship]` section controls the overall layout:

```toml
[cship]
lines = [
  "$cship.model  $cship.cost  $cship.context_bar",
  "$directory $git_branch",
]
```

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `lines` | `string[]` | `[]` | Each element is one statusline row. Supports `$cship.<module>` tokens and Starship passthrough tokens. |
| `format` | `string` | — | Starship-compatible format string. Split on `$line_break` to produce multiple rows. Takes priority over `lines` when both are set. |
| `width` | `integer` | — | Fallback terminal width (columns) for `$fill` when auto-detection fails (see [`$fill`](#fill-right-alignment)). |
| `width_offset` | `integer` | `3` | Columns Claude Code reserves around the statusline, subtracted from the terminal width for `$fill`. |

## Format String Syntax

All `format` fields (and the `lines` strings) use Starship-compatible format syntax:

| Syntax | Meaning |
|--------|---------|
| `$value` | Interpolate the variable named `value` |
| `$symbol` | Interpolate the module's configured symbol |
| `[text]($style)` | Render `text` with the ANSI style `$style` |
| `($group)` | Conditional group — renders only if all variables inside it are non-empty |
| `$line_break` | Insert a newline (for use in `format`, not `lines`) |

### Style values

Styles follow the same syntax as Starship:

```
"bold"
"italic"
"underline"
"bold green"
"fg:#c792ea"
"bold fg:#ff5370 bg:#1a1a2e"
"fg:208"              # 256-color index
```

Supported named colors: `black`, `red`, `green`, `yellow`, `blue`, `purple`, `cyan`, `white`, and their `bright_*` variants.
Hex colors: `#RRGGBB` (24-bit) or `#RGB` (shorthand).
256-color: numeric index `0`–`255`.

## Common Module Fields

All native CShip modules share these optional fields:

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Set `true` to hide this module entirely (silent `None`) |
| `style` | `string` | module default | ANSI style for the rendered output |
| `symbol` | `string` | module default | Prefix symbol prepended to the value |
| `format` | `string` | `"[$symbol$value]($style)"` | Controls how symbol, value, and style are combined |

---

## `[cship.model]` — Model Name

Displays the active Claude model name.

**Token:** `$cship.model`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | `"bold"` | ANSI style (fallback when no per-family style matches) |
| `symbol` | `string` | `""` | Prefix symbol |
| `format` | `string` | `"[$symbol$value]($style)"` | Format string; `$value` = model display name |
| `haiku_style` | `string` | — | Style applied when the key contains `"haiku"` (case-insensitive) |
| `sonnet_style` | `string` | — | Style applied when the key contains `"sonnet"` (case-insensitive) |
| `opus_style` | `string` | — | Style applied when the key contains `"opus"` (case-insensitive) |
| `family_style` | `table` | — | Map of substring → style, for families beyond haiku/sonnet/opus (e.g. `fable`) |

**Variables:** `$value` (display name, e.g. `Claude Sonnet 4.5`), `$symbol`, `$style`

Per-family styles are matched case-insensitively against `model.id` (e.g. `claude-opus-4-7`). If `id` is absent, `display_name` is used as the key instead — so a display name like `"My Sonnet Setup"` will trigger `sonnet_style`. `family_style` works the same way but lets you add arbitrary family names without waiting on a cship release — new model families can be styled the moment they ship. `haiku_style`/`sonnet_style`/`opus_style` take priority over a matching `family_style` entry. When several `family_style` keys match the same model, the longest key wins. An empty key is ignored (it would otherwise match every model) with a one-time warning. When no family style matches or is set, `style` is used as the fallback.

```toml
[cship.model]
symbol = "🤖 "
style  = "bold fg:#7aa2f7"

# Per-model colors
haiku_style  = "green"
sonnet_style = "cyan"
opus_style   = "magenta"

# Any other family
family_style.fable = "yellow"
```

For multiple entries, `family_style` can also be written as its own table instead of repeated dotted keys:

```toml
[cship.model.family_style]
fable = "yellow"
mythos = "red"
```

---

## `[cship.cost]` — Session Cost

Displays total session cost with threshold-based colour escalation. The display currency and conversion rate are configurable; the underlying value is always `total_cost_usd` (USD). Thresholds are evaluated against the converted display value (`total_cost_usd × conversion_rate`); configure them in your display currency.

**Token:** `$cship.cost`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | `"green"` | Base ANSI style |
| `symbol` | `string` | `""` | Prefix symbol |
| `format` | `string` | `"[$symbol$value]($style)"` | Format string |
| `warn_threshold` | `float` | — | Display-currency amount at which style switches to `warn_style` |
| `warn_style` | `string` | `"yellow"` | Style applied when cost ≥ `warn_threshold` |
| `critical_threshold` | `float` | — | Display-currency amount at which style switches to `critical_style` |
| `critical_style` | `string` | `"bold red"` | Style applied when cost ≥ `critical_threshold` |
| `currency_symbol` | `string` | `"$"` | Symbol prepended to the displayed value (e.g. `"£"`, `"€"`) |
| `conversion_rate` | `float` | `1.0` | Multiplier applied to `total_cost_usd` before display; thresholds are evaluated against the converted value, so express them in your display currency |

**Variables:** `$value` (e.g. `$1.23` or `£0.97` with a custom currency), `$symbol`, `$style`

```toml
[cship.cost]
warn_threshold     = 2.0
warn_style         = "yellow"
critical_threshold = 5.0
critical_style     = "bold red"
```

### Cost sub-field modules

Individual cost metrics can also be referenced directly:

| Token | Description |
|-------|-------------|
| `$cship.cost.total_cost_usd` | Total cost in USD |
| `$cship.cost.total_duration` (alias: `total_duration_ms`) | Total wall-clock duration, human-readable (`45s`, `1m30s`, `2h15m30s`, or `750ms` for sub-second) |
| `$cship.cost.total_api_duration` (alias: `total_api_duration_ms`) | Total API time, human-readable |
| `$cship.cost.total_lines_added` | Lines added this session |
| `$cship.cost.total_lines_removed` | Lines removed this session |

Each sub-field has its own `[cship.cost.<name>]` section with the same fields as the parent (`style`, `symbol`, `format`, `warn_threshold`, `warn_style`, `critical_threshold`, `critical_style`, `disabled`).

`total_duration` / `total_api_duration` and the `_ms`-suffixed names are accepted interchangeably as TOML keys and as `$cship.cost.…` variables — pick the spelling that reads better. Threshold values are still compared in raw milliseconds (e.g. `warn_threshold = 30000.0` fires at 30s).

```toml
[cship.cost.total_lines_added]
style = "green"
warn_threshold = 500
warn_style = "yellow"

[cship.cost.total_duration]
warn_threshold = 30000.0   # 30s, compared in raw ms
warn_style = "yellow"
```

---

## `[cship.context_bar]` — Context Window Progress Bar

Renders a visual ASCII progress bar showing context window usage.

**Token:** `$cship.context_bar`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | `"green"` | Base ANSI style |
| `symbol` | `string` | `""` | Prefix symbol |
| `format` | `string` | `"[$symbol$value]($style)"` | Format string |
| `width` | `integer` | `10` | Number of characters in the bar |
| `filled_char` | `string` | `"█"` | Character used for the filled portion. Any Unicode character is allowed. |
| `empty_char` | `string` | `"░"` | Character used for the empty portion. Any Unicode character is allowed. |
| `filled_text` | `string` | — | Text revealed one character per slot as the bar fills, in place of `filled_char`. The bar is as wide as the text, so `width` is ignored. Zero-width characters such as combining accents join the character before them, and the track keeps the text's display width, so the bar's width stays constant as it fills. Control characters are removed, and text with zero display width is ignored. Emoji made of several characters (skin tones, flags, joined emoji) aren't supported. |
| `full_at` | `float` | `100` | % at which the bar is drawn full. Set it to your auto-compact point (e.g. `95`) to finish the bar before Claude Code auto-compacts. Thresholds still compare the real percentage. Values that aren't a finite number above 0 are ignored; values above 100 never fill the bar. |
| `filled_style` | `string` | — | Style for the filled portion, in place of the threshold style. Not used when no context data is available (`empty_style` covers that state). |
| `track_style` | `string` | — | Style for the empty portion (the track), in place of the threshold style. Not used when no context data is available (`empty_style` covers that state). |
| `warn_threshold` | `float` | — | % at which style switches to `warn_style` |
| `warn_style` | `string` | `"yellow"` | Style at warn level |
| `critical_threshold` | `float` | — | % at which style switches to `critical_style` |
| `critical_style` | `string` | `"bold red"` | Style at critical level |
| `empty_style` | `string` | — | Style for the bar when no context data is available (e.g., `"dim"`) |

```toml
[cship.context_bar]
width              = 10
symbol             = " "
warn_threshold     = 40.0
warn_style         = "yellow"
critical_threshold = 70.0
critical_style     = "bold red"
```

For a circle-style bar (`●●●●○○○○○○40%`):

```toml
[cship.context_bar]
filled_char = "●"
empty_char  = "○"
```

To reveal text as the context window fills (`CONTEXT░░░░░░░ 50%`), complete by 95%:

```toml
[cship.context_bar]
filled_text = "CONTEXT WINDOW"
full_at     = 95
```

`filled_style` and `track_style` style the two parts of the bar on their own; the threshold style then covers only the percentage. Set them instead of styling `$value` in `format`: `$style` is left empty (`$symbol` takes the threshold style itself), and a style written directly in `format` stops where `$value` starts, so it reaches neither the bar nor any text after `$value` in the same span (put that text in a span of its own). A blank value counts as unset. When no context data is available, neither field applies: the whole bar takes `empty_style`, and `$style` and `format` styles work as usual. For a bar whose text sits on a dark track:

```toml
[cship.context_bar]
filled_text  = "CONTEXT WINDOW"
filled_style = "bold fg:#FFFFFF bg:#4C4C4C"
track_style  = "fg:#929292 bg:#000000"
```

---

## `[cship.context_window]` — Context Window Details

Displays detailed context window token counts. The parent token shows used/total summary.

**Token:** `$cship.context_window`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | — | ANSI style |
| `warn_threshold` | `float` | — | % threshold for warning |
| `warn_style` | `string` | — | Style at warn level |
| `critical_threshold` | `float` | — | % threshold for critical |
| `critical_style` | `string` | — | Style at critical level |
| `format` | `string` | — | Format string |

### Context window sub-field modules

| Token | Description |
|-------|-------------|
| `$cship.context_window.used_percentage` | % of context window used |
| `$cship.context_window.remaining_percentage` | % of context window remaining |
| `$cship.context_window.size` | Total context window size (tokens) |
| `$cship.context_window.total_input_tokens` | Input tokens currently in the context window |
| `$cship.context_window.total_output_tokens` | Output tokens of the last response |
| `$cship.context_window.current_usage_input_tokens` | Current turn input tokens |
| `$cship.context_window.current_usage_output_tokens` | Current turn output tokens |
| `$cship.context_window.current_usage_cache_creation_input_tokens` | Cache creation tokens |
| `$cship.context_window.current_usage_cache_read_input_tokens` | Cache read tokens |
| `$cship.context_window.used_tokens` | Token counts computed from `current_usage` (`input_tokens + cache_creation + cache_read`) and `context_window_size`. Percentage from the API's `used_percentage` field — may not equal `used/total × 100` as the API includes overhead (e.g. system prompt, tool schemas). Renders as e.g. `8%(79k/1000k)`; change this with `format` (see below). Returns nothing before first API call. |

Each sub-field supports `style`, `symbol`, `format`, `warn_threshold`, `warn_style`, `critical_threshold`, `critical_style`, `disabled`, and `invert_threshold`.

**`used_tokens` format:** `[cship.context_window.used_tokens]` accepts a `format` with the placeholders `{pct}` (integer `used_percentage`), `{used}` (tokens used, in thousands) and `{size}` (`context_window_size`, in thousands). The default is `{pct}%({used}k/{size}k)`. Unknown placeholders are left as written. A format with only placeholders and text is styled as a whole, so `style` and the threshold styles still apply; a format that uses `$value` or `$style` works as for the other sub-fields, with `$value` being the default output.

Since Claude Code 2.1.336, `used_percentage` is measured against the auto-compact window (400K by default on 1M models), or the full window when auto-compact is off, while `context_window_size` still reports the model's full window, so the default output mixes two denominators (e.g. `45%(181k/1000k)`). Claude Code does not send the auto-compact window size, so cship cannot print the matching denominator. Pick the numbers you want instead:

```toml
[cship.context_window.used_tokens]
format = "{used}k"            # 181k
# format = "{pct}%"           # 45%, against the auto-compact window
# format = "{used}k/{size}k"  # 181k/1000k, against the full window
warn_threshold = 70.0         # compares used_percentage
warn_style = "yellow"
```

**`invert_threshold`** — set to `true` for metrics where *low* is bad (e.g. `remaining_percentage`): the warning fires when value falls *below* the threshold.

```toml
[cship.context_window.remaining_percentage]
warn_threshold    = 30.0
warn_style        = "yellow"
critical_threshold = 10.0
critical_style    = "bold red"
invert_threshold  = true
```

---

## `[cship.vim]` — Vim Mode

Displays the current vim mode (NORMAL, INSERT, VISUAL, etc.). Returns nothing when vim mode is inactive.

**Token:** `$cship.vim`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | — | Base ANSI style |
| `symbol` | `string` | — | Prefix symbol |
| `format` | `string` | — | Format string |
| `normal_style` | `string` | `"bold green"` | Style applied in NORMAL mode |
| `insert_style` | `string` | `"bold blue"` | Style applied in INSERT mode |

```toml
[cship.vim]
normal_style = "bold green"
insert_style = "bold blue"
```

---

## `[cship.agent]` — Agent Name

Displays the active sub-agent name. Returns nothing when no agent is running.

**Token:** `$cship.agent`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | — | ANSI style |
| `symbol` | `string` | `"↳ "` | Prefix symbol |
| `format` | `string` | — | Format string |

```toml
[cship.agent]
symbol = "↳ "
style  = "fg:#9ece6a"
```

---

## `[cship.effort]` — Reasoning Effort

Displays the current reasoning effort level (`low`, `medium`, `high`, `xhigh`, or `max`), reflecting mid-session `/effort` changes. Returns nothing when the active model does not support the effort parameter.

**Token:** `$cship.effort` (alias for `$cship.effort.level`)

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | — | Base ANSI style (fallback when no per-level style matches) |
| `symbol` | `string` | — | Prefix symbol |
| `format` | `string` | — | Format string; `$value` = effort level |
| `low_style` | `string` | — | Style applied when the level is `low` |
| `medium_style` | `string` | — | Style applied when the level is `medium` |
| `high_style` | `string` | — | Style applied when the level is `high` |
| `xhigh_style` | `string` | — | Style applied when the level is `xhigh` |
| `max_style` | `string` | — | Style applied when the level is `max` |

**Variables:** `$value` (effort level, e.g. `high`), `$symbol`, `$style`

Per-level styles are matched case-insensitively against the effort level. When no per-level style matches or is set, `style` is used as the fallback.

```toml
[cship.effort]
symbol      = "⚡ "
style       = "dim"
high_style  = "yellow"
xhigh_style = "bold yellow"
max_style   = "bold red"
```

---

## `[cship.cycle_mode]` — Agent Mode

Displays the agent's active mode from the top-level `cycle_mode` field of the session JSON. [Antigravity CLI](/antigravity) sends `plan`, `auto` or `accept-edits`, and omits the field in its default mode, so the module renders nothing there. Claude Code and Codex do not send it. Any other value is shown as sent, with the base `style`.

**Token:** `$cship.cycle_mode`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | — | Base ANSI style. Used for every mode that has no per-mode style set, in place of the built-in colors |
| `symbol` | `string` | — | Prefix symbol |
| `format` | `string` | — | Format string; `$value` = mode |
| `plan_style` | `string` | `"bold cyan"` | Style applied in `plan` mode |
| `auto_style` | `string` | `"bold yellow"` | Style applied in `auto` mode |
| `accept_edits_style` | `string` | `"bold purple"` | Style applied in `accept-edits` mode |

**Variables:** `$value` (mode, e.g. `plan`), `$symbol`, `$style`

The style for a mode is its per-mode style if set, then `style`, then the built-in color. Modes are matched case-insensitively.

```toml
[cship.cycle_mode]
format     = "[$symbol$value]($style)"
symbol     = "⏸ "
plan_style = "bold green"
```

---

## `[cship.session]` — Session Identity

Displays session metadata (session ID, transcript path, output style, cship version).

**Token:** `$cship.session`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | — | ANSI style |
| `symbol` | `string` | — | Prefix symbol |
| `format` | `string` | — | Format string |

---

## `[cship.workspace]` — Workspace Directory

Displays the current working directory or project directory.

**Token:** `$cship.workspace`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | — | ANSI style |
| `symbol` | `string` | — | Prefix symbol |
| `format` | `string` | — | Format string |

---

## `[cship.git_branch]` (Git Branch) {#git-branch}

Displays the git branch of the session's directory (`workspace.current_dir`, or `cwd` when that is absent). cship walks up from that directory to the first `.git` and reads its `HEAD` file, so it needs no Starship and never runs `git`. A `.git` file, as in worktrees and submodules, is followed through its `gitdir:` line. A detached HEAD shows the first 7 characters of the commit hash through `detached_format`. Returns nothing outside a git repository.

**Token:** `$cship.git_branch`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | `"bold purple"` | ANSI style |
| `symbol` | `string` | `"⎇ "` | Prefix symbol |
| `format` | `string` | `"[$symbol$branch]($style)"` | Format string for a branch |
| `detached_format` | `string` | `"[$symbol@$branch]($style)"` | Format string for a detached HEAD |
| `truncation_length` | `integer` | `0` | Longest branch name shown, in characters (`0` shows it all) |
| `truncation_symbol` | `string` | `"…"` | Appended to a truncated branch name |

**Variables:** `$branch` (branch name, or the short hash when detached; `$value` works too), `$symbol`, `$style`

The field names match Starship's `[git_branch]`, so its `symbol`, `style` and truncation settings carry over.

Repositories that store refs in the reftable format (`git init --ref-format=reftable`) are not read, and the module renders nothing there. Use Starship's `$git_branch` for those.

```toml
[cship.git_branch]
style             = "bold green"
truncation_length = 24
```

---

## `[cship.usage_limits]` — API Usage Limits

Displays 5-hour and 7-day API utilization percentages with time-to-reset.

**Data sources (merged on every render):**

1. **stdin `rate_limits`** — Claude Code (v2.1+) sends `rate_limits` directly in the session JSON for Pro/Max subscribers. It carries the 5-hour and 7-day totals and needs no credential setup.
2. **OAuth API** — `https://api.anthropic.com/api/oauth/usage`, read with your OAuth token (stored in the OS credential store). In a Claude Code session it is consulted whether or not stdin has `rate_limits`: it is the only source of the per-model and extra-usage values, and its 5-hour and 7-day reading is used when stdin has none, or when it describes the same window with a higher percentage or a newer window. The fetch is coordinated across every concurrent `cship` process that uses the same Claude config directory, so running more sessions doesn't multiply API calls; results are shared for the configured TTL (default 60s). The one render that performs a refresh can take up to about 1.5 seconds. Set `stdin_only = true` to turn this source off. It is also skipped when the session uses a third-party API provider (`CLAUDE_CODE_USE_BEDROCK`, `CLAUDE_CODE_USE_VERTEX` or `CLAUDE_CODE_USE_FOUNDRY` set to `1`, `true`, `yes` or `on`), since the logged-in account's quota doesn't apply to that session; see the [FAQ](/faq#usage-limits-third-party-provider).

**Tokens:**

| Token | Renders |
|-------|---------|
| `$cship.usage_limits` | 5h + 7d window summary. Per-model and extra-usage sections are appended only when `show_per_model = true` (opt-in for backwards compatibility) |
| `$cship.usage_limits.per_model` | Only the per-model 7-day breakdown (opus/sonnet/cowork/oauth, then each model-scoped weekly limit such as fable) |
| `$cship.usage_limits.opus` | 7-day Opus utilization only, colored by *its own* utilization |
| `$cship.usage_limits.sonnet` | 7-day Sonnet utilization only, colored by *its own* utilization |
| `$cship.usage_limits.fable` | Fable weekly limit utilization only, colored by *its own* utilization (shorthand for `$cship.usage_limits.model.fable`) |
| `$cship.usage_limits.model.<key>` | One model-scoped weekly limit by key (see below), colored by *its own* utilization |
| `$cship.usage_limits.cowork` | 7-day Cowork utilization only, colored by *its own* utilization |
| `$cship.usage_limits.oauth_apps` | 7-day OAuth-apps utilization only, colored by *its own* utilization |
| `$cship.usage_limits.extra_usage` | Extra-credits display (only when the account has extra usage enabled) |
| `$cship.usage_limits.session` (alias `.five_hour`) | Only the 5h window, colored by *its own* utilization |
| `$cship.usage_limits.weekly` (alias `.seven_day`) | Only the 7d window, colored by *its own* utilization |

Claude Code sends no `rate_limits.five_hour` for an account without a 5-hour limit, and the usage API returns `five_hour: null`. In that case `$cship.usage_limits` leaves out the 5h part and `$cship.usage_limits.session` renders nothing. If only the session JSON omits it while the usage API does report a 5-hour window, cship shows the API's values. A missing 7-day window is handled the same way: its part is left out and `$cship.usage_limits.weekly` renders nothing. A window that is reported at 0% still renders.

Some models have their own weekly limit on top of the 7-day total. The usage API lists these in its `limits` list as `weekly_scoped` entries with a model scope, which cship reads for every model, keyed by the model's display name in lowercase with spaces and dots as `_` (`Fable` → `fable`, `Opus 5` → `opus_5`, `Opus 4.5` → `opus_4_5`). `$cship.usage_limits.fable` shows the Fable entry; `$cship.usage_limits.model.<key>` shows any other one, so a new model's limit can be shown without a cship release. Each renders nothing when the account has no such limit, and, like the other per-model tokens, nothing under `stdin_only`, under Codex, or in a third-party-provider session, since this value comes only from the usage API. Like every per-model token, each is colored by its own percentage, using the `style`, `warn_*` and `critical_*` fields of `[cship.usage_limits]`.

The sub-tokens let you place sections independently in your `lines` layout — e.g., keep the 5h/7d pair on one row and push per-model onto a second row.

Unlike `$cship.usage_limits` (whose threshold color keys off the *higher* of the two windows), the `session` and `weekly` tokens each escalate independently on their own percentage, as do the per-model tokens (`opus`, `sonnet`, `cowork`, `oauth_apps`, `fable`, `model.<key>`). Combined with the `{bar}` placeholder and `bar_width`, this lets you render a separate progress bar per window — one line for the 5h session, one for the 7d week — each turning yellow/red on its own:

```toml
[cship]
lines = [
  "$cship.usage_limits.session",
  "$cship.usage_limits.weekly",
]

[cship.usage_limits]
five_hour_format   = "5h {bar} {pct}%"
seven_day_format   = "7d {bar} {pct}%"
bar_width          = 20
warn_threshold     = 50
warn_style         = "yellow"
critical_threshold = 80
critical_style     = "bold red"
```

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | — | Base ANSI style |
| `format` | `string` | — | Reserved; use the per-section formats below |
| `five_hour_format` | `string` | `"5h: {pct}% resets in {reset}"` | Format for the 5h window |
| `seven_day_format` | `string` | `"7d: {pct}% resets in {reset}"` | Format for the 7d window |
| `opus_format` | `string` | `"opus {pct}%"` | Format for the 7-day Opus section |
| `sonnet_format` | `string` | `"sonnet {pct}%"` | Format for the 7-day Sonnet section |
| `cowork_format` | `string` | `"cowork {pct}%"` | Format for the 7-day Cowork section |
| `oauth_apps_format` | `string` | `"oauth {pct}%"` | Format for the 7-day OAuth-apps section |
| `fable_format` | `string` | `"fable {pct}%"` | Format for the Fable weekly limit (`$cship.usage_limits.fable` and the per-model breakdown). Takes precedence over `model_formats.fable` |
| `model_formats` | `table` | — | Map of model key → format for model-scoped weekly limits (`$cship.usage_limits.model.<key>` and the per-model breakdown), e.g. `model_formats = { opus_5 = "O5 {pct}%" }`. A key with no entry uses `"<key> {pct}%"` |
| `extra_usage_format` | `string` | `"{active} extra: {pct}% (${used}/${limit})"` | Format for the extra-usage section |
| `show_per_model` | `bool` | `false` | When `true`, `$cship.usage_limits` appends the per-model breakdown (opus, sonnet, cowork, oauth, then model-scoped weekly limits such as fable) to the default `5h \| 7d` output. The extra-usage section always renders when enabled, regardless of this flag. Default is `false` so existing status bars retain their pre-1.5 shape. |
| `separator` | `string` | `" \| "` | String placed between sections |
| `bar_width` | `integer` | `10` | Width (chars) of the `{bar}` placeholder |
| `bar_filled_char` | `string` | `"█"` | Filled character for `{bar}` |
| `bar_empty_char` | `string` | `"░"` | Empty character for `{bar}` |
| `warn_threshold` | `float` | — | % at which style switches to `warn_style` |
| `warn_style` | `string` | `"yellow"` | Style at warn level |
| `critical_threshold` | `float` | — | % at which style switches to `critical_style` |
| `critical_style` | `string` | `"bold red"` | Style at critical level |
| `stdin_only` | `bool` | `false` | When `true`, use only the 5h/7d values Claude Code sends in the session JSON. cship never reads the OAuth credential and never calls the usage API for this module, so per-model and extra-usage tokens and sections render nothing. Use it when you only show the 5h/7d windows and want no keychain read or API call on each refresh. `ttl` has no effect in this mode. |
| `ttl` | `integer` | `60` | OAuth usage refresh interval in seconds, shared across every concurrent `cship` process using the same Claude config directory — running more sessions does not multiply API calls. Increase to poll less often; decrease to poll more often. `0` would disable throttling, so it is treated as `1`. |

**Placeholders** (available in all `*_format` strings):

| Placeholder | Meaning |
|-------------|---------|
| `{pct}` | Percentage used as integer (e.g. `23`) |
| `{remaining}` | Percentage remaining as integer (e.g. `77`) |
| `{reset}` | Time-until-reset string (e.g. `4h12m`) |
| `{reset_at}` | Absolute local reset time — clock-only if today (e.g. `7:42 PM`), weekday-prefixed otherwise (e.g. `Mon 9:00 AM`); `?` if unknown, `now` if already past |
| `{pace}` | Signed headroom vs linear consumption — `+20%` (under pace), `-15%` (over pace), or `?` when unknown |
| `{bar}` | Proportional Unicode bar for this window (e.g. `████░░░░░░`), sized by `bar_width`. **`five_hour_format` / `seven_day_format` only** (and the `session` / `weekly` tokens); not substituted in the per-model or extra-usage formats. |

**Placeholders specific to `extra_usage_format`** (the standard `{remaining}` percentage placeholder does **not** apply here — use `{remaining_credits}` instead):

| Placeholder | Meaning |
|-------------|---------|
| `{used}` | Extra credits consumed, in dollars (e.g. `12.34`) |
| `{limit}` | Monthly extra-credit limit, in dollars (e.g. `50`) |
| `{remaining_credits}` | Remaining extra-credit budget, in dollars (e.g. `138.05`) |
| `{active}` | `⚡` when 5h or 7d utilization is at 100% (actively consuming extra credits), `💤` otherwise |

**Prerequisites:** If Claude Code sends `rate_limits` in its session JSON (v2.1+, Pro/Max plans), no setup is needed for the 5h/7d totals. Per-model breakdowns and extra-usage data always come from the OAuth API — on Linux/WSL2 cship reads the token from `.credentials.json` in Claude Code's config dir (`$CLAUDE_CONFIG_DIR` when set, else `~/.claude`), which Claude Code writes at login. See [FAQ](/faq#usage-limits-linux) for details.

```toml
[cship.usage_limits]
ttl                = 300       # 5 minutes; shared across sessions, so raising it just polls less often overall
five_hour_format   = "5h {pct}% resets at {reset_at} ({reset})"
seven_day_format   = "7d {pct}% resets at {reset_at} ({reset})"
opus_format        = "opus {pct}%"
sonnet_format      = "sonnet {pct}%"
fable_format       = "fable {pct}% resets in {reset}"
extra_usage_format = "{active} extra {pct}% (${used}/${limit})"
separator          = " | "
warn_threshold     = 70.0
warn_style         = "bold yellow"
critical_threshold = 90.0
critical_style     = "bold red"
```

### Composing with sub-tokens

Place per-model and extra usage on a separate line from the 5h/7d summary:

```toml
[cship]
lines = [
  "$cship.model $cship.cost",
  "$cship.usage_limits",
  "$cship.usage_limits.per_model $cship.usage_limits.extra_usage",
]
```

Each sub-token returns nothing when its data is absent, so the row collapses cleanly on accounts without a given breakdown.

### Hiding a usage period

To hide one of the two main windows, set its format **and** the separator to empty strings. For example, to show only the 5-hour window:

```toml
[cship.usage_limits]
seven_day_format = ""
separator        = ""
```

To show only the 7-day window:

```toml
[cship.usage_limits]
five_hour_format = ""
separator        = ""
```

Setting both formats to `""` effectively hides the combined token. Per-model sections render only when the API returns data for that model, so they disappear automatically on accounts that don't expose a given breakdown.

### Claude Enterprise plans

On Enterprise, the OAuth usage API only populates `extra_usage` (the standard
5h/7d fields are `null`). `cship.usage_limits` automatically renders just the
`extra_usage` line, and threshold styling falls back to `extra_usage_utilization`.

If `cship.usage_limits` is empty on Enterprise, run `cship explain` for
specific diagnostics.

---

## `[cship.account]` — Authenticated Account

Displays which Anthropic account the active Claude Code session is signed in to — handy for telling work and personal accounts apart at a glance. Unless `CSHIP_ACCOUNT` is set (see below), profile data is fetched once from the OAuth `/api/oauth/profile` endpoint and cached for 24 hours (the profile rarely changes). The OAuth token is held only for the duration of the fetch — never written to disk, cache, stdout, or stderr.

**Token:** `$cship.account`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | — | ANSI style applied to the rendered value |
| `symbol` | `string` | `""` | Prefix symbol prepended to the value |
| `format` | `string` | `"{label}"` | Format string built from the placeholders below |
| `ttl` | `integer` | `86400` | Cache TTL in seconds (default 24h). The cache is also invalidated automatically when you switch accounts (token fingerprint change). |
| `labels` | `table` | — | Opt-in map from raw organization name → friendly label, e.g. `{ "Fulcrum Genomics" = "work", "Personal Workspace" = "personal" }` |

**Placeholders** (available in `format`):

| Placeholder | Meaning |
|-------------|---------|
| `{label}` | Resolved label: a `labels` mapping for the organization if present, else the raw organization name, else the account display name |
| `{organization}` | Raw organization name (e.g. `Fulcrum Genomics`) |
| `{display_name}` | Account display name (e.g. `Nils`) |
| `{email}` | Account email — treat as PII; opt in by referencing it in `format` |
| `{tier}` | Organization rate-limit tier (e.g. `default_claude_max_5x`) |
| `{type}` | Organization type (e.g. `claude_team`, `personal`) |

**Launcher-provided account (`CSHIP_ACCOUNT`):** Before the OAuth fetch, the module checks the `CSHIP_ACCOUNT` environment variable. When set, it is parsed as compact JSON with the same fields the profile exposes — `organization_name`, `organization_tier`, `organization_type`, `account_display_name`, `account_email` (all optional, non-secret) — and rendered directly, skipping the keychain read and the network call. When absent or unparseable, the module falls back to the OAuth fetch above.

This lets a multi-account launcher supply the account for a session whose token the module can't use: Claude Code strips `CLAUDE_CODE_OAUTH_TOKEN` from the status subprocess, so a launcher that injects a per-session token would otherwise be reported as the last interactive login. The launcher resolves the account at launch (where it holds the token) and passes the non-secret result here — a tool-agnostic contract; a token is never placed in the variable.

**Third-party API providers:** The module renders nothing when the session uses Amazon Bedrock, Google Vertex AI or Microsoft Foundry (`CLAUDE_CODE_USE_BEDROCK`, `CLAUDE_CODE_USE_VERTEX` or `CLAUDE_CODE_USE_FOUNDRY` set to `1`, `true`, `yes` or `on`), because the logged-in subscription's account isn't the one that session bills to. The OAuth credential is not read. A `CSHIP_ACCOUNT` value from a launcher is still rendered. See the [FAQ](/faq#usage-limits-third-party-provider).

Because field values render verbatim, a launcher can also embed ANSI color in them (a different color per profile, or per plan tier) when one fixed `style` isn't enough.

```
CSHIP_ACCOUNT='{"organization_name":"Acme Corp","organization_tier":"Team","account_display_name":"work"}'
```

**Prerequisites:** Unless `CSHIP_ACCOUNT` is set, requires an OAuth token in the OS credential store (the same credential used by `usage_limits`). On Linux/WSL2 this is `.credentials.json` in Claude Code's config dir (`$CLAUDE_CONFIG_DIR` when set, else `~/.claude`), which Claude Code writes at login. If the module renders nothing, run `cship explain cship.account` for a diagnosis (missing credential, expired token, unreachable API, or a malformed `CSHIP_ACCOUNT` value).

```toml
[cship.account]
symbol = " "
style  = "bold fg:#7aa2f7"
format = "{label}"

# Map raw org names to short labels
[cship.account.labels]
"Fulcrum Genomics" = "work"
"Personal Workspace" = "personal"
```

To show more detail, reference additional placeholders:

```toml
[cship.account]
format = "{display_name} @ {organization}"
```

---

## `[cship.compactions]` — Context Compactions

Counts how many times the current session's context was compacted, so you can tell when a long session is due for a fresh start. Claude Code does not send this number to the statusline, so cship reads it from the session transcript (`transcript_path`): every compaction writes a line with `"subtype":"compact_boundary"`, and `compactMetadata.trigger` records whether it was `auto` or `manual` (`/compact`). Claude Code can copy earlier entries forward, so compactions are counted by unique `uuid`, not by line.

The module renders nothing while the count is 0 (set `show_zero = true` to show `0`), and also when the transcript file has not been created yet.

**Tokens:**

| Token | Description |
|-------|-------------|
| `$cship.compactions` | All compactions, rendered through `format` (default `↻ 2`) |
| `$cship.compactions.auto` | Automatic compactions only (bare count) |
| `$cship.compactions.manual` | `/compact` compactions only (bare count) |

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module and its sub-tokens |
| `style` | `string` | — | ANSI style |
| `symbol` | `string` | `"↻ "` | Prefix symbol |
| `format` | `string` | `"{total}"` | Format string built from the placeholders below |
| `warn_threshold` | `float` | — | Count at which `warn_style` applies |
| `warn_style` | `string` | — | Style at or above `warn_threshold` |
| `critical_threshold` | `float` | — | Count at which `critical_style` applies |
| `critical_style` | `string` | — | Style at or above `critical_threshold` |
| `show_zero` | `bool` | `false` | Render `0` instead of hiding the module (and its sub-tokens) before the first compaction |

**Placeholders** (available in `format`):

| Placeholder | Meaning |
|-------------|---------|
| `{total}` | All compactions this session |
| `{auto}` | Compactions Claude Code triggered automatically |
| `{manual}` | Compactions started with `/compact` |

A `format` made of placeholders and plain text is prefixed with `symbol` and styled as a whole, threshold styles included. A format that uses `$value`, `$symbol` or `[...]($style)` follows the [format string syntax](#format-string-syntax) instead, with `$value` being the total; note that `( )` is a conditional group there, so write literal parentheses only in a plain format.

Thresholds compare against the rendered count: the total for `$cship.compactions`, the auto or manual count for the sub-tokens. The sub-tokens inherit `style` and the threshold fields, and can override them (plus `symbol`, `format` and `disabled`) in `[cship.compactions.auto]` / `[cship.compactions.manual]`, like the other sub-field modules.

```toml
[cship.compactions]
symbol             = "↻ "
format             = "{total} ({auto}a/{manual}m)"   # ↻ 3 (2a/1m)
warn_threshold     = 2.0
warn_style         = "yellow"
critical_threshold = 4.0
critical_style     = "bold red"
```

The transcript is read on each render, but only lines containing `compact_boundary` are parsed, so a 50 MB transcript adds roughly 20 to 30 ms. The file is read once per render however many compaction tokens the line uses.

---

## `[cship.peak_usage]` — Peak-Time Indicator

Shows when Anthropic's peak-time rate limiting is likely active, based on current time relative to US Pacific business hours. Returns nothing outside peak hours so the indicator disappears entirely.

The check is purely time-based (Mon–Fri, default 07:00–17:00 Pacific) — no network calls.

**Token:** `$cship.peak_usage`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Hide this module |
| `style` | `string` | — | ANSI style |
| `symbol` | `string` | `"⏰ "` | Prefix symbol |
| `format` | `string` | `"[$symbol$value]($style)"` | Format string; `$value` = `Peak` |
| `start_hour` | `integer` | `7` | Start of peak window in US Pacific time (0–23) |
| `end_hour` | `integer` | `17` | End of peak window in US Pacific time, exclusive (0–24). Use `24` to mean through end of day |

**Variables:** `$value` (`Peak`), `$symbol`, `$style`

US Pacific DST is handled automatically — PDT (UTC−7) from the second Sunday of March to the first Sunday of November, PST (UTC−8) otherwise.

```toml
[cship.peak_usage]
symbol     = "⏰ "
style      = "fg:#e0af68"
start_hour = 7
end_hour   = 17
```

---

## `[cship.starship_prompt]` — Full Starship Prompt

Renders your entire Starship-configured prompt in a single call. Unlike per-module passthrough (e.g., `$directory`, `$git_branch`), this token invokes `starship prompt` to produce the complete rendered prompt with all configured modules.

**Token:** `$starship_prompt`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Set to `true` to hide this token silently |

```toml
[cship.starship_prompt]
disabled = false
```

---

## `[cship.omp_prompt]` (Full Oh My Posh Prompt)

Renders your [Oh My Posh](https://ohmyposh.dev) prompt as one row by invoking `oh-my-posh print primary`. Needs `oh-my-posh` on your `PATH`; without it the token renders nothing. See [Oh My Posh passthrough](/passthrough#omp-prompt) for what cship strips from the output.

**Token:** `$omp_prompt`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `disabled` | `bool` | `false` | Set to `true` to hide this token silently |
| `config` | `string` | `$POSH_THEME`, then Oh My Posh's default theme | Oh My Posh config passed as `--config`. A path (`~/` is expanded) or a URL. A local path that doesn't exist renders nothing with a warning |
| `keep_input_line` | `bool` | `false` | Keep the last line of a multi-line prompt (the input line with the prompt symbol). By default it is dropped |

```toml
[cship.omp_prompt]
config = "~/.config/ohmyposh/theme.omp.json"
```

---

## `$fill` — Fill / Right-Alignment {#fill-right-alignment}

`$fill` expands to fill the remaining horizontal space on a line, pushing whatever follows it to the right. Multiple `$fill` tokens on one line split the leftover space evenly, so content after the last `$fill` is right-aligned to the edge. This mirrors Starship's [`fill`](https://starship.rs/config/#fill) module.

**Token:** `$fill` — configured via `[cship.fill]`.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `symbol` | `string` | `"."` | Character used to fill the gap. Use `" "` for an invisible gap. |
| `style` | `string` | `"bold black"` | ANSI style applied to the fill characters. |
| `disabled` | `bool` | `false` | When `true`, the `$fill` token renders as nothing (literal spaces around it in your format still remain). |

```toml
[cship]
lines = ["$cship.model $cship.cost $fill $cship.context_bar $fill $cship.usage_limits"]

[cship.fill]
symbol = "·"
style  = "fg:#414868"
```

A line whose only visible content is `$fill` (e.g. every module on it rendered empty) is dropped rather than emitting a bare full-width rule, consistent with how cship omits empty lines.

### ⚠️ Terminal-width limitation (read before using)

`$fill` needs to know the terminal width, and **Claude Code does not provide it** to the statusline command — there's no `$COLUMNS`, no controlling tty, and no width field in its JSON ([claude-code#22115](https://github.com/anthropics/claude-code/issues/22115)). cship works around this on **macOS and Linux** by walking up the process tree to Claude Code's controlling terminal and reading its size. This is best-effort:

- **Windows**, the **web/desktop apps**, and other no-tty environments can't be detected — cship falls back to `[cship] width` (if set) and then to **80 columns**.
- The width resolution order is: detected terminal width → `$COLUMNS` → `[cship] width` → `80`, then minus `[cship] width_offset` (default `3`, ≈2 left + 1 right) to account for the margin Claude Code reserves.
- If right-alignment looks a few columns off, tune `width_offset`; if detection isn't available in your environment, pin `[cship] width` to your terminal's column count.
- **Nerd Font glyphs** may be measured one column narrower than they render (a Unicode-width limitation shared by Starship), which can nudge alignment by a column per glyph.
