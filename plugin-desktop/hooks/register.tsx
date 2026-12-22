import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register, Timer } from 'claude-code'

import type { Segment } from '../types'

const lines = atom({ plugin: 'cship-desktop', key: 'lines' } as const, null)
// The session exposes no effort or per-request token getter: each main-loop request
// carries them. Kept in state, not variables, so a reload of the mod does not lose them.
const effortLevel = atom({ plugin: 'cship-desktop', key: 'effort' } as const, null)
const lastUsage = atom({ plugin: 'cship-desktop', key: 'usage' } as const, null)

const BASIC = ['black', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'white']
// xterm's bright colours (SGR 90-97, palette 8-15). Named colours would draw them as the
// plain ones, and bright black, the usual dim grey, would vanish on a dark theme.
const BRIGHT = ['#7f7f7f', '#ff0000', '#00ff00', '#ffff00', '#5c5cff', '#ff00ff', '#00ffff', '#ffffff']

const hex = (n: number | undefined) => (n ?? 0).toString(16).padStart(2, '0')

// The xterm 256-colour palette: 16 basic colours, a 6x6x6 cube, then 24 greys.
function palette(n: number): string | undefined {
  if (n < 8) return BASIC[n]
  if (n < 16) return BRIGHT[n - 8]
  if (n < 232) {
    const level = (v: number) => (v === 0 ? 0 : 55 + v * 40)
    const c = n - 16

    return `#${hex(level(Math.floor(c / 36)))}${hex(level(Math.floor(c / 6) % 6))}${hex(level(c % 6))}`
  }
  if (n < 256) return `#${hex(8 + (n - 232) * 10).repeat(3)}`

  return undefined
}

// cship prints ANSI for a terminal; the desktop band draws styled Text instead.
export function parseAnsi(raw: string): Segment[] {
  const text = raw
    .replace(/\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g, '')
    // Nerd Font icons live in Private Use Areas, which the app's fonts draw as boxes.
    .replace(/[\u{E000}-\u{F8FF}\u{F0000}-\u{FFFFD}\u{100000}-\u{10FFFD}] ?/gu, '')
  const out: Segment[] = []
  let style: Omit<Segment, 'text'> = {}
  let last = 0
  const push = (s: string) => {
    if (s) out.push({ text: s, ...style })
  }

  for (const m of text.matchAll(/\x1b\[([0-9;]*)m/g)) {
    push(text.slice(last, m.index))
    last = m.index + m[0].length
    const codes = m[1] ? m[1].split(';').map(Number) : [0]
    for (let i = 0; i < codes.length; i++) {
      const c = codes[i] ?? 0
      if (c === 0) style = {}
      else if (c === 1) style = { ...style, bold: true }
      else if (c === 2) style = { ...style, dim: true }
      else if (c === 22) style = { ...style, bold: undefined, dim: undefined }
      else if (c === 39) style = { ...style, color: undefined }
      else if (c >= 30 && c <= 37) style = { ...style, color: BASIC[c - 30] }
      else if (c >= 90 && c <= 97) style = { ...style, color: BRIGHT[c - 90] }
      else if (c === 38 || c === 48 || c === 58) {
        // Backgrounds (48) and underline colours (58) are skipped: the band draws foreground only.
        const isForeground = c === 38
        if (codes[i + 1] === 5) {
          if (isForeground) style = { ...style, color: palette(codes[i + 2] ?? 0) }
          i += 2
        } else if (codes[i + 1] === 2) {
          if (isForeground) style = { ...style, color: `#${hex(codes[i + 2])}${hex(codes[i + 3])}${hex(codes[i + 4])}` }
          i += 4
        }
      }
    }
  }
  push(text.slice(last))

  return out
}

// claude-opus-5-5[1m] -> Opus 5.5, as the status line's display_name has it.
export function displayName(id: string): string {
  const parts = id
    .replace(/\[.*\]$/, '')
    .replace(/^claude-/, '')
    .split('-')
    .filter(p => !/^\d{8}$/.test(p))
  // Older ids put the version first: claude-3-5-sonnet.
  const at = parts.findIndex(p => !/^\d+$/.test(p))
  if (at === -1) return id
  const family = parts[at] ?? ''
  const version = at === 0 ? parts.slice(1) : parts.slice(0, at)

  return [family.charAt(0).toUpperCase() + family.slice(1), version.join('.')].filter(Boolean).join(' ')
}

let isRunning = false
let isPending = false
let ticker: Timer | undefined
let lastProblem: string | undefined

// Toast a problem once, until it changes.
function warn($: EngineInterface, problem: string) {
  if (problem !== lastProblem) $.ui.toast(`cship-desktop: ${problem}`)
  lastProblem = problem
}

async function render($: EngineInterface): Promise<Segment[][] | null> {
  // A terminal has cship's own status line: run it only for a surface that draws the band.
  if (!(await $.session.surfaces()).some(s => s !== 'terminal')) return null

  const [model, usage, info, cwd, root, id, version, effort, current, now] = await Promise.all([
    $.session.model(),
    // `summary` is counted locally; `full` would send token-count requests.
    $.session.usage({ breakdown: 'summary' }),
    $.session.info(),
    $.session.cwd(),
    $.session.root(),
    $.session.id(),
    $.session.version(),
    read($, effortLevel),
    read($, lastUsage),
    $.clock.now(),
  ])
  const { breakdown, tokens, window } = usage.context
  // A statusLine command gets its percentage against the auto-compact window, which can be
  // smaller than the model's; the engine's own `percent` is against the model's.
  const limit = breakdown?.isAutoCompactEnabled ? breakdown.rawMaxTokens : window
  const percent = tokens === undefined ? undefined : Math.min(100, Math.round((tokens / limit) * 100))
  const limits = Object.fromEntries(
    usage.rateLimits
      .filter(l => l.kind === 'five_hour' || l.kind === 'seven_day')
      .map(l => [
        l.kind,
        {
          used_percentage: l.percentUsed,
          ...(l.resetsAt ? { resets_at: Math.floor(Date.parse(l.resetsAt) / 1000) } : {}),
        },
      ]),
  )
  const input = {
    cwd,
    session_id: id,
    transcript_path: info.transcriptPath,
    version: version.version,
    model: { id: model, display_name: displayName(model) },
    ...(effort ? { effort: { level: effort } } : {}),
    ...(info.agentType ? { agent: { name: info.agentType } } : {}),
    workspace: { current_dir: cwd, project_dir: root },
    cost: {
      ...(usage.cost ? { total_cost_usd: usage.cost.usd } : {}),
      total_duration_ms: now - usage.startedAt,
    },
    context_window: {
      context_window_size: window,
      ...(tokens === undefined ? {} : { total_input_tokens: tokens }),
      ...(percent === undefined ? {} : { used_percentage: percent, remaining_percentage: 100 - percent }),
      // The engine drops `tokens` on a compaction, while `current` still holds the request before it.
      ...(current && tokens !== undefined ? { current_usage: current } : {}),
    },
    ...(Object.keys(limits).length ? { rate_limits: limits } : {}),
  }

  const run = (bin: string) => $.process.run([bin], { stdin: JSON.stringify(input), timeoutMs: 10_000 })
  let result
  try {
    result = await run('cship')
  } catch (onPath) {
    // The app may not inherit the shell's PATH: fall back to where the installers
    // (~/.local/bin) and `cargo install` (~/.cargo/bin) put cship. If none runs, report
    // the PATH error, which says more than a fallback's "not found" (a timeout, say).
    const isWindows = info.platform === 'windows'
    const home = isWindows ? await $.env.get('USERPROFILE') : await $.env.get('HOME')
    const exe = `cship${isWindows ? '.exe' : ''}`
    for (const dir of home ? ['.local/bin', '.cargo/bin'] : []) {
      try {
        result = await run(`${home}/${dir}/${exe}`)
        break
      } catch {
        // try the next location
      }
    }
    if (!result) throw onPath
  }
  if (result.exitCode !== 0 && !result.stdout.trim()) {
    throw new Error(result.stderr.trim().split('\n')[0] || `cship exited with ${result.exitCode}`)
  }
  lastProblem = undefined

  return result.stdout
    .split('\n')
    .map(parseAnsi)
    .filter(row => row.some(s => s.text.trim() !== ''))
}

async function refresh($: EngineInterface): Promise<void> {
  if (isRunning) {
    isPending = true
    return
  }
  isRunning = true

  try {
    const rows = await render($)
    await update($, lines, () => rows)
  } catch (error) {
    warn($, `could not run cship (${error instanceof Error ? error.message : String(error)})`)
    await update($, lines, () => null)
  } finally {
    isRunning = false
    if (isPending) {
      isPending = false
      void refresh($)
    }
  }
}

async function refreshAfter<E, R>($: EngineInterface, e: E, next: (e: E) => Promise<R>): Promise<R> {
  const result = await next(e)
  void refresh($)

  return result
}

export const register: Register = on => {
  on('turn.step', async function* ($, e, next) {
    const result = yield* next(e)
    if (!e.agentId) {
      // A model without effort sends none: clear the level rather than keep the last one.
      const level = typeof e.effort === 'string' ? e.effort : null
      await update($, effortLevel, () => level)
      // cship reads its token fields and ignores the rest.
      const { usage } = result
      if (usage) await update($, lastUsage, () => usage)
    }

    return result
  })

  on('session.start', async ($, e, next) => {
    const result = await next(e)
    void refresh($)
    // Usage limits move between turns too.
    ticker?.cancel()
    ticker = $.clock.every(60_000, () => void refresh($))

    return result
  })

  on('turn.complete', refreshAfter)
  on('session.measure', refreshAfter)
  // A phone joining a terminal session wants the band too.
  on('session.attach', refreshAfter)
  on('session.compact', refreshAfter)

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    // The terminal draws the real cship status line.
    if (e.surface === 'terminal' || e.props.hasSurvey) return next(e)

    const shown = await read($, lines)
    if (!shown?.length) return next(e)

    const { Box, Text } = $.ui.resolve(e)

    return (
      <Box flexDirection="column">
        {shown.map((segments, row) => (
          <Text key={`row-${row}`} mono>
            {segments.map((s, i) => (
              <Text key={`seg-${i}`} color={s.color} bold={s.bold} dimColor={s.dim}>
                {s.text}
              </Text>
            ))}
          </Text>
        ))}
      </Box>
    )
  })
}
