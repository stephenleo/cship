import { expect, mock, test } from 'claude-code/testing'

import { displayName, parseAnsi } from '../hooks/register'

test('cship colours become styled segments', async () => {
  expect(parseAnsi('\x1b[38;2;193;95;60m󰚩 Opus\x1b[0m ↻ \x1b[1;38;2;247;118;142m3\x1b[0m')).toEqual([
    { text: 'Opus', color: '#c15f3c' },
    { text: ' ↻ ' },
    { text: '3', bold: true, color: '#f7768e' },
  ])
})

test('a background colour does not leak into the text style', async () => {
  expect(parseAnsi('\x1b[48;2;30;30;46;38;2;205;214;244mOpus\x1b[0m')).toEqual([{ text: 'Opus', color: '#cdd6f4' }])
})

test('model ids read as the status line names them', async () => {
  expect(displayName('claude-opus-5-5[1m]')).toBe('Opus 5.5')
  expect(displayName('claude-sonnet-4-5-20250929')).toBe('Sonnet 4.5')
})

test('the timed refresh still passes the effort a turn set', async ($, on) => {
  const clock = mock.clock(on)
  const sent: string[] = []
  on('session.surfaces', async () => ({ value: ['desktop'] }))
  on('session.model', async () => ({ value: 'claude-opus-5-5' }))
  on('session.usage', async () => ({ value: { startedAt: 0, context: { window: 200_000 }, rateLimits: [] } }))
  on('session.info', async () => ({ value: { transcriptPath: '/t.jsonl' } }))
  on('session.cwd', async () => ({ value: '/w' }))
  on('session.id', async () => ({ value: 's' }))
  on('process.run', async (_$, e) => {
    sent.push(e.init?.stdin ?? '')
    return { value: { exitCode: 0, stdout: 'line\n', stderr: '' } }
  })
  on('session.start', async (_$, e) => ({ cwd: e.cwd }))
  on('turn.step', async function* (_$, e) {
    return { turnId: e.turnId, index: e.index, answer: '', toolUses: [], stopReason: 'end_turn', usage: null }
  })

  await $.session.start({ cwd: '/w', surface: 'desktop', isInteractive: true })
  for await (const _ of $.turn.step({ turnId: 't', index: 0, model: 'claude-opus-5-5', effort: 'high', messageCount: 1 })) {
  }
  await clock.advance(60_000)

  expect(JSON.parse(sent.at(-1) ?? '{}').effort).toEqual({ level: 'high' })
})
