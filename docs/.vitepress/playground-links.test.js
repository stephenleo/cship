// Tests for the "Try in playground" links (playground-links.js) and the shared
// base64url encoder. Run with `npm test` in docs/. The render checks need the
// wasm build (wasm/build.sh) and are skipped without it.

import { test } from 'node:test'
import assert from 'node:assert/strict'
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { createMarkdownRenderer } from 'vitepress'
import { toBase64Url, fromBase64Url } from './theme/playground/base64url.js'
import {
  isCshipConfigFence,
  playgroundConfig,
  playgroundHref,
  playgroundLinksPlugin,
  rendersInBrowser,
} from './playground-links.js'

const docsDir = fileURLToPath(new URL('..', import.meta.url))
const repoDir = fileURLToPath(new URL('../..', import.meta.url))
const wasmDir = fileURLToPath(new URL('./wasm/', import.meta.url))

test('base64url round-trips UTF-8 text and uses only URL-safe characters', () => {
  for (const text of ['', 'a', 'ab', 'abc', '[cship.model]\nsymbol = "🤖 "\n', ' \u00ff~~~???>>>']) {
    const encoded = toBase64Url(text)
    assert.match(encoded, /^[A-Za-z0-9_-]*$/)
    assert.equal(fromBase64Url(encoded), text)
  }
  // `?>>` encodes to `Pz4+` in standard base64.
  assert.equal(toBase64Url('?>>'), 'Pz4-')
})

// The Rust tests check that `cship share` prints exactly this link.
test("a `cship share` link decodes with the playground's decoder", () => {
  const fixture = (name) =>
    readFileSync(`${repoDir}tests/fixtures/${name}`, 'utf8').replace(/\r\n/g, '\n')
  const [base, fragment] = fixture('share_url.txt').trim().split('#config=')
  assert.equal(base, 'https://cship.dev/playground')
  assert.equal(fromBase64Url(fragment), fixture('share_filtered.toml'))
  assert.equal(fragment, toBase64Url(fixture('share_filtered.toml')))
})

test('cship config fences follow TomlBlock::is_cship_config', () => {
  assert.equal(isCshipConfigFence('toml'), true)
  assert.equal(isCshipConfigFence('TOML{2}'), true)
  assert.equal(isCshipConfigFence('toml:line-numbers [cship.toml]'), true)
  assert.equal(isCshipConfigFence('toml [~/.config/starship.toml]'), true)
  assert.equal(isCshipConfigFence('toml [~/.codex/config.toml]'), false)
  assert.equal(isCshipConfigFence('tomlx'), false)
  assert.equal(isCshipConfigFence('sh'), false)
})

test('a block with a layout opens as written', () => {
  const body = '[cship]\nlines = ["$cship.model $git_branch"]\n\n[cship.model]\nstyle = "bold"\n'
  assert.deepEqual(playgroundConfig(body), {
    config: body,
    tokens: ['cship.model', 'git_branch'],
    added: null,
  })
  const format = '[cship]\nformat = "$cship.cost$line_break$cship.model"\n'
  assert.equal(playgroundConfig(format).config, format)
})

test('a fragment gets a lines row with one token per table', () => {
  const body =
    '[cship.cost.total_lines_added]\nstyle = "green"\n\n[cship.cost.total_duration]\nwarn_style = "yellow"\n'
  const target = playgroundConfig(body)
  assert.equal(target.added, 'lines = ["$cship.cost.total_lines_added $cship.cost.total_duration"]')
  assert.equal(
    target.config,
    `[cship]\nlines = ["$cship.cost.total_lines_added $cship.cost.total_duration"]\n\n${body}`,
  )
})

test('free-form map tables count as their module', () => {
  assert.deepEqual(playgroundConfig('[cship.model.family_style]\nfable = "yellow"\n').tokens, [
    'cship.model',
  ])
  const both = '[cship.usage_limits]\nttl = 60\n\n[cship.usage_limits.model_formats]\nx = "{pct}"\n'
  assert.deepEqual(playgroundConfig(both).tokens, ['cship.usage_limits'])
})

test('the row goes into an existing [cship] table or before the first header', () => {
  const withTable = '[cship]\nwidth_offset = 4\n\n[cship.fill]\nsymbol = "·"\n\n[cship.cost]\n'
  assert.equal(
    playgroundConfig(withTable).config,
    '[cship]\nlines = ["$fill $cship.cost"]\nwidth_offset = 4\n\n[cship.fill]\nsymbol = "·"\n\n[cship.cost]\n',
  )
  const withTopLevel = '"$schema" = "x"\n\n[cship.vim]\nnormal_style = "green"\n'
  assert.equal(
    playgroundConfig(withTopLevel).config,
    '"$schema" = "x"\n\n[cship]\nlines = ["$cship.vim"]\n\n[cship.vim]\nnormal_style = "green"\n',
  )
})

test('multi-line strings are not read as tables or keys', () => {
  const body = '[cship]\nlines = [\n  """\n  [cship.model]\n  $cship.cost\n  """,\n]\n'
  assert.deepEqual(playgroundConfig(body).tokens, ['cship.cost'])
  const fragment = '[cship.cost]\nformat = """\nlines = 1\n[cship.nope]\n"""\n'
  assert.deepEqual(playgroundConfig(fragment).tokens, ['cship.cost'])
})

test('no link when nothing in the layout renders in the browser', () => {
  assert.equal(playgroundConfig('"$schema" = "https://cship.dev/config-schema.json"\n'), null)
  assert.equal(playgroundConfig('[cship.account]\nformat = "{label}"\n'), null)
  assert.equal(playgroundConfig('[cship.account.labels]\n"Org" = "work"\n'), null)
  assert.equal(playgroundConfig('[cship.compactions]\nsymbol = "x"\n'), null)
  assert.equal(playgroundConfig('[cship.git_branch]\nsymbol = "x"\n'), null)
  assert.equal(playgroundConfig('[cship.starship_prompt]\ndisabled = false\n'), null)
  assert.equal(playgroundConfig('[cship.omp_prompt]\ndisabled = false\n'), null)
  assert.equal(playgroundConfig('[cship]\nlines = ["$directory $git_branch"]\n'), null)
  assert.equal(playgroundConfig('[cship]\nlines = ["$cship.account"]\n'), null)
  assert.equal(rendersInBrowser('cship.compactions.auto'), false)
  assert.equal(rendersInBrowser('cship.accounting'), true)
})

/** The token names cship renders, from ALL_NATIVE_MODULES in src/modules/mod.rs. */
function nativeTokens() {
  const src = readFileSync(`${repoDir}src/modules/mod.rs`, 'utf8')
  const list = src.match(/ALL_NATIVE_MODULES: &\[&str\] = &\[([^\]]*)\]/)[1]
  return new Set([...list.matchAll(/"([^"]+)"/g)].map((m) => m[1]))
}

/** Every docs page with its rendered links: [{ file, info, body, href }]. */
async function docsBlocks() {
  const md = await createMarkdownRenderer(docsDir, {
    config: (md) => md.use(playgroundLinksPlugin, { base: '/' }),
  })
  const blocks = []
  for (const file of readdirSync(docsDir).filter((f) => f.endsWith('.md'))) {
    const src = readFileSync(`${docsDir}${file}`, 'utf8')
    const env = {}
    const tokens = md.parse(src, env)
    for (const [idx, token] of tokens.entries()) {
      if (token.type !== 'fence' || !/^toml\b/i.test(token.info.trim())) continue
      const html = md.renderer.rules.fence(tokens, idx, md.options, env, md.renderer)
      const href = html.match(/class="try-playground"><a href="([^"]+)"/)?.[1] ?? null
      blocks.push({ file, info: token.info, body: token.content, href })
    }
  }
  return blocks
}

test('docs pages get a link on each block the rule allows', async () => {
  const blocks = await docsBlocks()
  const known = nativeTokens()
  const linked = blocks.filter((b) => b.href)
  assert.ok(linked.length >= 35, `only ${linked.length} linked blocks`)
  for (const file of ['configuration.md', 'showcase.md']) {
    assert.ok(linked.some((b) => b.file === file), `no links on ${file}`)
  }
  // Every showcase config has a layout, so every one gets a link.
  for (const b of blocks.filter((b) => b.file === 'showcase.md')) {
    assert.ok(b.href, `showcase block without a link:\n${b.body}`)
  }
  for (const b of blocks) {
    const target = isCshipConfigFence(b.info) ? playgroundConfig(b.body) : null
    assert.equal(b.href, target && playgroundHref(target.config), `${b.file}:\n${b.body}`)
    if (!target) continue
    const decoded = fromBase64Url(b.href.split('#config=')[1])
    assert.ok(decoded.endsWith(b.body.slice(b.body.indexOf('['))), `${b.file}: block not kept`)
    if (target.added) {
      for (const t of target.tokens) {
        assert.ok(known.has(t) || t === 'fill' || t === 'starship_prompt', `unknown token ${t}`)
      }
    }
  }
})

const wasmBuilt = existsSync(`${wasmDir}cship_wasm.js`)

test('each linked config renders a statusline in the playground renderer', { skip: !wasmBuilt && 'run wasm/build.sh first' }, async () => {
  const wasm = await import(`${wasmDir}cship_wasm.js`)
  wasm.initSync({ module: readFileSync(`${wasmDir}cship_wasm_bg.wasm`) })
  const stdin = readFileSync(`${repoDir}tests/fixtures/sample_input_full.json`, 'utf8')
  for (const b of (await docsBlocks()).filter((b) => b.href)) {
    const config = fromBase64Url(b.href.split('#config=')[1])
    const out = wasm.render(stdin, config, 100)
    // peak_usage shows only during US Pacific business hours.
    const { tokens } = playgroundConfig(b.body)
    if (tokens.filter(rendersInBrowser).every((t) => t === 'cship.peak_usage')) continue
    assert.ok(out.replace(/\x1b\[[0-9;]*m/g, '').trim(), `${b.file}: empty render for\n${config}`)
  }
})
