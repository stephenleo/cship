---
title: Playground
description: Edit a cship config in the browser and see the statusline it renders.
aside: false
---

<script setup>
import Playground from './.vitepress/theme/playground/Playground.vue'
</script>

# Playground

Edit a config below and see the statusline cship renders for a sample Claude Code session. The renderer is cship itself, compiled to WebAssembly, so the output matches what `cship` prints in your terminal for the same config and session JSON. Nothing you type leaves the page.

Start from a [preset](/configuration#presets), pick a sample session, and use **Copy link** to share the result: the config is stored in the link itself. To get such a link for the config you already use, run `cship share` in a terminal.

<Playground />

## What the browser can't render {#limits}

- **Usage limits** come only from the `rate_limits` field of the sample session, as with `[cship.usage_limits] stdin_only = true`. The playground never calls the usage API. Edit the session JSON to try other values.
- **Starship and Oh My Posh passthrough** (`$directory`, `$git_branch`, `$starship_prompt`, `$omp_prompt` and every other non-`cship` token) renders nothing, since there is no `starship` or `oh-my-posh` binary to run. The same goes for anything else that shells out or reads local files: `$cship.account`, `$cship.compactions` and `$cship.git_branch` stay empty.
- **Width** for `$fill` comes from the Width box, minus `[cship] width_offset`, in place of the terminal width cship detects.
- **Times** such as usage-limit resets and `$cship.peak_usage` use your browser's clock and time zone.

To try a config against your own session, run [`cship explain`](/#debugging) in a terminal.
