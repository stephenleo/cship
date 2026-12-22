import { expect, mock, test } from 'claude-code/testing'
import type { On, SessionContextUsage } from 'claude-code'

import { displayName, parseAnsi } from '../hooks/register'

test('cship colours become styled segments', async () => {
  expect(parseAnsi('\x1b[38;2;193;95;60m󰚩 Opus\x1b[0m ↻ \x1b[1;38;2;247;118;142m3\x1b[0m')).toEqual([
    { text: 'Opus', color: '#c15f3c' },
    { text: ' ↻ ' },
    { text: '3', bold: true, color: '#f7768e' },
  ])
})

test('a 256-palette colour keeps its colour', async () => {
  expect(parseAnsi('\x1b[38;5;208mOpus\x1b[0m')).toEqual([{ text: 'Opus', color: '#ff8700' }])
})

test('bright colours keep their brightness', async () => {
  expect(parseAnsi('\x1b[90mgit\x1b[0m \x1b[38;5;9m!\x1b[0m \x1b[38;5;1mx\x1b[0m')).toEqual([
    { text: 'git', color: '#7f7f7f' },
    { text: ' ' },
    { text: '!', color: '#ff0000' },
    { text: ' ' },
    { text: 'x', color: 'red' },
  ])
})

test('a background colour does not leak into the text style', async () => {
  expect(parseAnsi('\x1b[48;2;30;30;46;38;2;205;214;244mOpus\x1b[0m')).toEqual([{ text: 'Opus', color: '#cdd6f4' }])
})

test('model ids read as the status line names them', async () => {
  expect(displayName('claude-opus-5-5[1m]')).toBe('Opus 5.5')
  expect(displayName('claude-sonnet-4-5-20250929')).toBe('Sonnet 4.5')
  expect(displayName('claude-3-5-sonnet-20241022')).toBe('Sonnet 3.5')
})

// A desktop session whose cship runs only from `bin` (~/.local/bin by default), as when the
// app lacks the shell's PATH. `pathError` is what running plain `cship` fails with.
function desktopSession(
  on: On,
  sent: string[],
  {
    bin = '/home/me/.local/bin/cship',
    pathError = 'not found',
    context = { window: 200_000, tokens: 14 },
    breakdown = {},
  }: { bin?: string; pathError?: string; context?: SessionContextUsage; breakdown?: object } = {},
) {
  on('session.surfaces', async () => ({ value: ['desktop'] }))
  on('session.model', async () => ({ value: 'claude-opus-5-5' }))
  on('session.usage', async (_$, e) => ({
    value: {
      startedAt: 0,
      // The engine adds the breakdown only when asked.
      context: { ...context, ...(e.breakdown === 'summary' ? { breakdown: breakdown as SessionContextUsage['breakdown'] } : {}) },
      rateLimits: [{ kind: 'five_hour', percentUsed: 11, resetsAt: '2026-12-15T10:19:00Z' }],
    },
  }))
  on('session.info', async () => ({ value: { transcriptPath: '/t.jsonl' } }))
  on('session.cwd', async () => ({ value: '/w/sub' }))
  on('session.root', async () => ({ value: '/w' }))
  on('session.id', async () => ({ value: 's' }))
  on('session.version', async () => ({ value: { version: '2.1.345' } }))
  on('env.get', async (_$, e) => ({ value: e.name === 'HOME' ? '/home/me' : undefined }))
  on('process.run', async (_$, e) => {
    if (e.argv[0] === 'cship') return { deny: pathError }
    if (e.argv[0] !== bin) throw new Error('not found')
    sent.push(e.init?.stdin ?? '')
    return { value: { exitCode: 0, stdout: 'line\n', stderr: '', isStdoutTruncated: false, isStderrTruncated: false } }
  })
  on('session.start', async (_$, e) => ({ cwd: e.cwd }))
  on('turn.step', async function* (_$, e) {
    return {
      turnId: e.turnId,
      index: e.index,
      answer: '',
      toolUses: [],
      stopReason: 'end_turn',
      usage: { input_tokens: 3, output_tokens: 4, cache_read_input_tokens: 5, cache_creation_input_tokens: 6, model: 'claude-opus-5-5' },
    }
  })
}

test('the timed refresh passes cship what a statusLine command gets', async ($, on) => {
  const clock = mock.clock(on)
  const sent: string[] = []
  desktopSession(on, sent)

  await $.session.start({ cwd: '/w/sub', surface: 'desktop', isInteractive: true })
  for await (const _ of $.turn.step({ turnId: 't', index: 0, model: 'claude-opus-5-5', effort: 'high', messageCount: 1 })) {
  }
  await clock.advance(60_000)

  const input = JSON.parse(sent.at(-1) ?? '{}')
  expect(input.effort).toEqual({ level: 'high' })
  expect(input.workspace).toEqual({ current_dir: '/w/sub', project_dir: '/w' })
  expect(input.rate_limits).toEqual({ five_hour: { used_percentage: 11, resets_at: 1797329940 } })
  expect(input.context_window.current_usage).toMatchObject({
    input_tokens: 3,
    output_tokens: 4,
    cache_creation_input_tokens: 6,
    cache_read_input_tokens: 5,
  })
  expect(input.cost.total_cost_usd).toBeUndefined()
})

for (const [isAutoCompactEnabled, expected] of [
  [true, 31],
  [false, 12],
] as const) {
  test(`with auto-compact ${isAutoCompactEnabled ? 'on' : 'off'}, context use is ${expected}%`, async ($, on) => {
    const clock = mock.clock(on)
    const sent: string[] = []
    desktopSession(on, sent, {
      context: { window: 1_000_000, tokens: 123_900, percent: 12 },
      breakdown: { isAutoCompactEnabled, rawMaxTokens: 400_000 },
    })

    await $.session.start({ cwd: '/w/sub', surface: 'desktop', isInteractive: true })
    await clock.advance(60_000)

    expect(JSON.parse(sent.at(-1) ?? '{}').context_window).toMatchObject({
      context_window_size: 1_000_000,
      used_percentage: expected,
    })
  })
}

test('after a compaction, the old token counts are not sent', async ($, on) => {
  const clock = mock.clock(on)
  const sent: string[] = []
  desktopSession(on, sent, { context: { window: 200_000 } })

  await $.session.start({ cwd: '/w/sub', surface: 'desktop', isInteractive: true })
  for await (const _ of $.turn.step({ turnId: 't', index: 0, model: 'claude-opus-5-5', effort: 'high', messageCount: 1 })) {
  }
  await clock.advance(60_000)

  expect(JSON.parse(sent.at(-1) ?? '{}').context_window).toEqual({ context_window_size: 200_000 })
})

test('a model without effort clears the level', async ($, on) => {
  const clock = mock.clock(on)
  const sent: string[] = []
  desktopSession(on, sent)

  await $.session.start({ cwd: '/w/sub', surface: 'desktop', isInteractive: true })
  for await (const _ of $.turn.step({ turnId: 't', index: 0, model: 'claude-opus-5-5', effort: 'high', messageCount: 1 })) {
  }
  for await (const _ of $.turn.step({ turnId: 't', index: 1, model: 'claude-haiku-5-5', messageCount: 2 })) {
  }
  await clock.advance(60_000)

  expect(JSON.parse(sent.at(-1) ?? '{}').effort).toBeUndefined()
})

test('a cargo install is found in ~/.cargo/bin', async ($, on) => {
  const clock = mock.clock(on)
  const sent: string[] = []
  desktopSession(on, sent, { bin: '/home/me/.cargo/bin/cship' })

  await $.session.start({ cwd: '/w/sub', surface: 'desktop', isInteractive: true })
  await clock.advance(60_000)

  expect(sent.length).toBeGreaterThan(0)
})

test('when no fallback runs, the toast names the PATH error', async ($, on) => {
  const clock = mock.clock(on)
  const toasts: string[] = []
  desktopSession(on, [], { bin: '/nowhere/cship', pathError: 'timed out after 10000ms' })
  on('ui.toast', async (_$, e) => {
    toasts.push(JSON.stringify(e))
    return { value: undefined }
  })

  await $.session.start({ cwd: '/w/sub', surface: 'desktop', isInteractive: true })
  await clock.advance(60_000)

  expect(toasts.some(t => t.includes('timed out'))).toBe(true)
})
