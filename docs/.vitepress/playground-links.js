// Adds a "Try in playground" link under every ```toml block on the docs pages
// that the playground can render. The link opens /playground with the block's
// config in the URL fragment (#config=<base64url>), which Playground.vue reads
// on load. The links are made at build time, so they are plain links in the
// static HTML. The rule for which blocks get a link, and what a fragment-only
// block gets added, is in docs/contributing.md ("Docs examples").

import { toBase64Url } from './theme/playground/base64url.js'

// Tables that hold free-form maps rather than a module's options: the token for
// [cship.account.labels] is $cship.account.
const MAP_TABLES = new Set(['labels', 'family_style', 'model_formats'])

// cship tables whose token has no `cship.` prefix.
const PLAIN_TOKENS = new Set(['fill', 'starship_prompt', 'omp_prompt'])

// Native modules the playground can't render: they run a subprocess or read
// local files (see "What the browser can't render" in docs/playground.md).
const NO_BROWSER_OUTPUT = ['cship.account', 'cship.compactions', 'cship.git_branch']

/** The VitePress title in a fence's info string (```toml [title]), if any. */
function fenceTitle(info) {
  const start = info.indexOf('[')
  if (start < 0) return null
  const end = info.indexOf(']', start)
  return end < 0 ? null : info.slice(start + 1, end).trim()
}

/**
 * Whether a fence is a cship config block. Mirrors `TomlBlock::is_cship_config`
 * in src/doc_blocks.rs, which the docs TOML test uses: a toml fence that is
 * untitled or titled with a file name ending in cship.toml or starship.toml.
 */
export function isCshipConfigFence(info) {
  const trimmed = info.trim()
  const langEnd = trimmed.search(/[\s{:[]/)
  const lang = langEnd < 0 ? trimmed : trimmed.slice(0, langEnd)
  if (lang.toLowerCase() !== 'toml') return false
  const title = fenceTitle(trimmed.slice(lang.length))
  return title === null || title.endsWith('cship.toml') || title.endsWith('starship.toml')
}

/** Whether the playground renders anything for `token` (without `$`). */
export function rendersInBrowser(token) {
  if (!token.startsWith('cship.')) return false
  return !NO_BROWSER_OUTPUT.some((m) => token === m || token.startsWith(`${m}.`))
}

/** The `$` token for a table path below `cship` (["model", "family_style"] → "cship.model"). */
function tableToken(parts) {
  const end = parts.findIndex((p) => MAP_TABLES.has(p))
  const path = end < 0 ? parts : parts.slice(0, end)
  if (path.length === 0) return null
  if (path.length === 1 && PLAIN_TOKENS.has(path[0])) return path[0]
  return `cship.${path.join('.')}`
}

/**
 * A line-based read of a docs TOML block, enough to place a layout: the
 * `[cship]` table's lines, whether it sets `lines` or `format`, the tables
 * below `cship`, and where the first table header is. Lines inside multi-line
 * strings are skipped.
 */
function scan(body) {
  const lines = body.split('\n')
  const result = { lines, cshipText: [], hasLayout: false, tables: [], firstHeader: -1, cshipHeader: -1 }
  let table = null // the current table's path, null before the first header
  let openString = null // the delimiter of an open multi-line string
  lines.forEach((line, i) => {
    if (openString) {
      if (table?.length === 1 && table[0] === 'cship') result.cshipText.push(line)
      if (line.split(openString).length % 2 === 0) openString = null
      return
    }
    const header = line.match(/^\s*\[\s*([^[\]]+?)\s*\]\s*(#.*)?$/)
    if (header) {
      table = header[1].split('.').map((p) => p.trim().replace(/^"(.*)"$/, '$1'))
      if (result.firstHeader < 0) result.firstHeader = i
      if (table[0] === 'cship') {
        if (table.length === 1) result.cshipHeader = i
        else result.tables.push(table.slice(1))
      }
      return
    }
    if (/^\s*\[\[/.test(line)) {
      table = ['[[array]]']
      return
    }
    const inCship = table?.length === 1 && table[0] === 'cship'
    if (inCship) {
      result.cshipText.push(line)
      if (/^\s*(lines|format)\s*=/.test(line)) result.hasLayout = true
    } else if (table === null && /^\s*cship\s*\.\s*(lines|format)\s*=/.test(line)) {
      result.cshipText.push(line)
      result.hasLayout = true
    }
    for (const delim of ['"""', "'''"]) {
      if (line.split(delim).length % 2 === 0) openString = delim
    }
  })
  return result
}

/**
 * What a "Try in playground" link for a cship config block opens, or null when
 * the block gets no link.
 *
 * - A block that sets `[cship] lines` or `format` opens as written.
 * - A fragment (only module tables such as `[cship.model]`) opens with
 *   `lines = ["$cship.model"]` added, one token per table, in order, so the
 *   options it shows render. The row goes in the block's `[cship]` table if it
 *   has one, else in a new `[cship]` table before the first table header.
 * - No link when nothing in the layout renders in the browser: no `$cship.*`
 *   token, or only `$cship.account`, `$cship.compactions` and `$cship.git_branch`.
 *
 * Returns { config, tokens, added } where `tokens` are the layout's `$cship`
 * and table tokens (without `$`) and `added` is the row that was added, if any.
 */
export function playgroundConfig(body) {
  const s = scan(body)
  if (s.hasLayout) {
    const tokens = [...new Set(s.cshipText.join('\n').match(/\$(cship\.[A-Za-z0-9_.]*[A-Za-z0-9_]|[A-Za-z_][A-Za-z0-9_]*)/g) ?? [])].map((t) => t.slice(1))
    if (!tokens.some(rendersInBrowser)) return null
    return { config: body, tokens, added: null }
  }
  const tokens = [...new Set(s.tables.map(tableToken).filter(Boolean))]
  if (!tokens.some(rendersInBrowser)) return null
  const added = `lines = [${JSON.stringify(tokens.map((t) => `$${t}`).join(' '))}]`
  const lines = [...s.lines]
  if (s.cshipHeader >= 0) lines.splice(s.cshipHeader + 1, 0, added)
  else lines.splice(s.firstHeader, 0, '[cship]', added, '')
  return { config: lines.join('\n'), tokens, added }
}

/** The playground URL path and fragment that opens `config`. */
export function playgroundHref(config, base = '/') {
  return `${base}playground#config=${toBase64Url(config)}`
}

/** markdown-it plugin: appends the link after each cship config fence it applies to. */
export function playgroundLinksPlugin(md, { base = '/' } = {}) {
  const fence = md.renderer.rules.fence
  md.renderer.rules.fence = (tokens, idx, options, env, self) => {
    const html = fence(tokens, idx, options, env, self)
    const token = tokens[idx]
    if (!isCshipConfigFence(token.info)) return html
    const target = playgroundConfig(token.content)
    if (!target) return html
    const title = target.added
      ? `Opens this example in the playground with ${target.added} added to [cship] so it renders`
      : 'Opens this config in the playground'
    const href = md.utils.escapeHtml(playgroundHref(target.config, base))
    return (
      `${html}<p class="try-playground"><a href="${href}" title="${md.utils.escapeHtml(title)}">` +
      'Try in playground</a></p>\n'
    )
  }
}
