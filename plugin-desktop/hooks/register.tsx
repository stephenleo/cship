import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register, Timer } from 'claude-code'

import type { Segment } from '../types'

const lines = atom({ plugin: 'cship-desktop', key: 'lines' } as const, null)
// The session exposes no effort getter: each main-loop request carries it.
// Kept in state, not a variable, so a reload of the mod does not lose it.
const effortLevel = atom({ plugin: 'cship-desktop', key: 'effort' } as const, null)

const BASIC = ['black', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'white']

const hex = (n: number | undefined) => (n ?? 0).toString(16).padStart(2, '0')

// cship prints ANSI for a terminal; the desktop band draws styled Text instead.
export function parseAnsi(raw: string): Segment[] {
  const text = raw
    .replace(/\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g, '')
    // Nerd Font icons live in Private Use Areas, which the app's fonts draw as boxes.
    .replace(/[\uE000-\uF8FF\u{F0000}-\u{FFFFD}\u{100000}-\u{10FFFD}] ?/gu, '')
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
      else if (c >= 90 && c <= 97) style = { ...style, color: BASIC[c - 90] }
      else if (c === 38 && codes[i + 1] === 2) {
        style = { ...style, color: `#${hex(codes[i + 2])}${hex(codes[i + 3])}${hex(codes[i + 4])}` }
        i += 4
      } else if ((c === 38 || c === 48 || c === 58) && codes[i + 1] === 5) i += 2
      // Backgrounds and underline colours: the band draws foreground only.
      else if ((c === 48 || c === 58) && codes[i + 1] === 2) i += 4
    }
  }
  push(text.slice(last))

  return out
}

// claude-opus-5-5[1m] -> Opus 5.5, as the status line's display_name has it.
export function displayName(id: string): string {
  const [family, ...version] = id
    .replace(/\[.*\]$/, '')
    .replace(/^claude-/, '')
    .split('-')
    .filter(p => !/^\d{8}$/.test(p))

  const name = family ? family.charAt(0).toUpperCase() + family.slice(1) : id

  return [name, version.join('.')].filter(Boolean).join(' ')
}

const plain = (s: string) => s.replace(/\x1b\[[0-9;]*m/g, '').trim()

let isRunning = false
let isPending = false
let ticker: Timer | undefined
let hasWarned = false

async function refresh($: EngineInterface): Promise<void> {
  // A terminal has cship's own status line: run it only for a surface that draws the band.
  if (!(await $.session.surfaces()).some(s => s !== 'terminal')) return

  if (isRunning) {
    isPending = true
    return
  }
  isRunning = true

  try {
    const [model, usage, info, cwd, id, effort] = await Promise.all([
      $.session.model(),
      $.session.usage(),
      $.session.info(),
      $.session.cwd(),
      $.session.id(),
      read($, effortLevel),
    ])
    const now = await $.clock.now()
    const { percent, tokens, window } = usage.context
    const input = {
      cwd,
      session_id: id,
      transcript_path: info.transcriptPath,
      model: { id: model, display_name: displayName(model) },
      ...(effort ? { effort: { level: effort } } : {}),
      workspace: { current_dir: cwd, project_dir: cwd },
      cost: { total_cost_usd: usage.cost?.usd ?? 0, total_duration_ms: now - usage.startedAt },
      context_window: {
        context_window_size: window,
        total_input_tokens: tokens ?? 0,
        ...(percent === undefined ? {} : { used_percentage: percent, remaining_percentage: 100 - percent }),
      },
    }
    // The app may not inherit the shell's PATH: fall back to where the installers put cship.
    const home = info.configRoot?.replace(/[\\/]\.claude[\\/]?$/, '')
    const installed = `${home}/.local/bin/cship${info.platform === 'windows' ? '.exe' : ''}`
    const run = (bin: string) => $.process.run([bin], { stdin: JSON.stringify(input), timeoutMs: 10_000 })
    const result = await run('cship').catch(() => run(installed)).catch(() => undefined)
    if (!result) {
      if (!hasWarned) $.ui.toast('cship-desktop: cship not found on PATH or in ~/.local/bin')
      hasWarned = true
      await update($, lines, () => null)
      return
    }
    const { stdout } = result
    const shown = stdout.split('\n').filter((l: string) => plain(l) !== '')

    await update($, lines, () => shown.map(parseAnsi))
  } finally {
    isRunning = false
    if (isPending) {
      isPending = false
      void refresh($)
    }
  }
}

export const register: Register = on => {
  on('turn.step', async function* ($, e, next) {
    const level = e.effort
    if (!e.agentId && typeof level === 'string') await update($, effortLevel, () => level)

    return yield* next(e)
  })

  on('session.start', async ($, e, next) => {
    const result = await next(e)
    void refresh($)
    // Usage limits move between turns too.
    ticker?.cancel()
    ticker = $.clock.every(60_000, () => void refresh($))

    return result
  })

  on('turn.complete', async ($, e, next) => {
    const result = await next(e)
    void refresh($)

    return result
  })

  on('session.measure', async ($, e, next) => {
    const result = await next(e)
    void refresh($)

    return result
  })

  // A phone joining a terminal session wants the band too.
  on('session.attach', async ($, e, next) => {
    const result = await next(e)
    void refresh($)

    return result
  })

  on('session.compact', async ($, e, next) => {
    const result = await next(e)
    void refresh($)

    return result
  })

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
