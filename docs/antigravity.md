# Antigravity CLI

cship can draw the status line of Google's [Antigravity CLI](https://antigravity.google/docs/cli/statusline) (`agy`) as well as Claude Code. agy runs a `statusLine` command the same way Claude Code does and pipes it a session JSON of nearly the same shape, so the same `cship.toml` / `starship.toml` config drives both.

## Setup

The installers (`install.sh` / `install.ps1`, see the [Guide](/)) find `~/.gemini/antigravity-cli` and offer Antigravity CLI in their agent menu. If you keep it checked, they add the `statusLine` entry to `~/.gemini/antigravity-cli/settings.json`, creating the file if needed. A `statusLine` you already set is left as is.

To set it up by hand, add this to `~/.gemini/antigravity-cli/settings.json` (on Windows, `%USERPROFILE%\.gemini\antigravity-cli\settings.json`) and restart agy:

```json [~/.gemini/antigravity-cli/settings.json]
{
  "statusLine": {
    "type": "command",
    "command": "cship"
  }
}
```

To use a specific config file, pass it in the command, such as `"command": "cship --config /absolute/path/to/cship.toml"`.

`cship uninstall` removes this `statusLine` entry again, as long as its command runs cship. A `statusLine` for another tool is kept.

cship recognizes agy by the top-level `"product": "antigravity"` in the session JSON. Run `cship explain` with a captured payload on stdin to check what each module renders.

## What maps from Antigravity CLI

Fields with the same name as in Claude Code are read as usual. A few have their own name in agy, and cship reads those when the Claude Code field is absent.

| cship module / token | Antigravity CLI source |
|---|---|
| `$cship.model` | `model.display_name` and `model.id` |
| `$cship.effort` | `model.effort` (Claude Code sends `effort.level`) |
| `$cship.cost` | `cost.total_usd` (Claude Code sends `cost.total_cost_usd`). Duration and line counts are not sent |
| `$cship.context_bar`, `$cship.context_window.*` | `context_window`, same fields as Claude Code |
| `$cship.usage_limits` | `quota` buckets, see [Usage limits](#usage-limits) |
| `$cship.compactions` | `CHECKPOINT` steps in the transcript at `transcript_path` |
| `$cship.cycle_mode` | `cycle_mode` (`plan`, `auto` or `accept-edits`). agy omits it in its default mode, so the token renders nothing there |
| `$cship.workspace.*`, `$cship.cwd`, `$cship.session_id`, `$cship.version`, `$cship.vim`, `$cship.agent` | the fields of the same name, when agy sends them |
| Starship passthrough (`$git_branch`, ...) | runs `starship module` as usual |

## Usage limits

agy reports its quota as buckets under `quota`, each with `remaining_fraction` (0 to 1), `reset_time` and `reset_in_seconds`. cship shows the share used, so a `remaining_fraction` of `0.25` renders as 75%. The reset time comes from `reset_time`, or from `reset_in_seconds` when `reset_time` is missing.

cship maps these buckets onto its 5h and 7d windows:

| Model in use | 5h window | 7d window |
|---|---|---|
| Gemini models, and any model cship does not recognize | `gemini-5h` | `gemini-weekly` |
| Third-party models routed through agy (a name with `Claude`, `Anthropic`, `Opus`, `Sonnet`, `Haiku` or `GPT`) | `3p-5h` | `3p-weekly` |

The model is matched on whole words of `model.id` and `model.display_name`. Buckets with other ids are not shown, and a window whose bucket is missing or has no `remaining_fraction` is left out, the same way as a missing window under Claude Code. These bucket ids come from agy payloads seen so far; agy may add or rename buckets.

Under agy cship never reads the Claude Code login, so the usage API is skipped and `$cship.usage_limits` shows only agy's own quota. The per-model tokens (`opus`, `sonnet`, `fable`, `model.<key>`, ...) and `extra_usage` render nothing, and `[cship.usage_limits] stdin_only` makes no difference.

A config that shows both windows with their reset times:

```toml
[cship]
lines = ["$cship.model $cship.effort $cship.usage_limits"]

[cship.usage_limits]
five_hour_format = "5h {pct}% ({reset})"
seven_day_format = "7d {pct}% ({reset})"
```

## Differences from Claude Code

- **Account.** `$cship.account` only works through the [`CSHIP_ACCOUNT`](/faq#account-setup) environment variable, since the Claude login describes a different account.
- **Compactions.** agy writes each compaction to its transcript as a step with `"type": "CHECKPOINT"`, without saying whether it was automatic or from `/compact`. `$cship.compactions` counts these steps, and `{auto}` / `{manual}` in its `format` stay at 0. `$cship.compactions.auto` and `$cship.compactions.manual` render nothing.
- **Not sent by agy:** `$cship.output_style` and the `$cship.cost` duration and line-count sub-fields render nothing.
- **Fields cship does not read yet,** such as `plan_tier`, `agent_state`, `vcs` and `sandbox`, have no cship token.
