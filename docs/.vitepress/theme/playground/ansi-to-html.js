// Convert terminal text with ANSI SGR escapes (what `cship` prints) to HTML
// spans with inline styles. Handles the 16 basic colours, the 256-colour
// palette and truecolor for foreground and background, plus bold, dim, italic,
// underline, inverse, strikethrough and reset. Other CSI and OSC sequences are
// dropped.

// The 16 basic colours, close to a common dark terminal theme.
const BASIC = [
  '#15161e', '#f7768e', '#9ece6a', '#e0af68', '#7aa2f7', '#bb9af7', '#7dcfff', '#a9b1d6',
  '#414868', '#ff899d', '#9fe044', '#faba4a', '#8db0ff', '#c7a9ff', '#a4daff', '#c0caf5',
]

const hex = (n) => n.toString(16).padStart(2, '0')
const rgb = (r, g, b) => `#${hex(r)}${hex(g)}${hex(b)}`

// xterm 256-colour palette: 16 basic, a 6x6x6 cube, then 24 greys.
function color256(n) {
  if (n < 16) return BASIC[n]
  if (n < 232) {
    const i = n - 16
    const level = (v) => (v === 0 ? 0 : 55 + v * 40)
    return rgb(level(Math.floor(i / 36)), level(Math.floor(i / 6) % 6), level(i % 6))
  }
  const grey = 8 + (n - 232) * 10
  return rgb(grey, grey, grey)
}

const clamp = (v) => Math.max(0, Math.min(255, Number.isFinite(v) ? v : 0))

function escapeHtml(s) {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
}

function emptyState() {
  return { fg: null, bg: null, bold: false, dim: false, italic: false, underline: false, inverse: false, strike: false }
}

// Parse an extended colour (`5;n` or `2;r;g;b`) starting at codes[i]. Returns
// the colour and the number of extra parameters consumed.
function extendedColor(codes, i) {
  if (codes[i] === 5 && i + 1 < codes.length) return [color256(clamp(codes[i + 1])), 2]
  if (codes[i] === 2 && i + 3 < codes.length) {
    return [rgb(clamp(codes[i + 1]), clamp(codes[i + 2]), clamp(codes[i + 3])), 4]
  }
  return [null, codes.length - i]
}

function applySgr(state, params) {
  const codes = params === '' ? [0] : params.split(';').map((p) => (p === '' ? 0 : Number(p)))
  for (let i = 0; i < codes.length; i++) {
    const c = codes[i]
    if (c === 0) Object.assign(state, emptyState())
    else if (c === 1) state.bold = true
    else if (c === 2) state.dim = true
    else if (c === 3) state.italic = true
    else if (c === 4) state.underline = true
    else if (c === 7) state.inverse = true
    else if (c === 9) state.strike = true
    else if (c === 22) state.bold = state.dim = false
    else if (c === 23) state.italic = false
    else if (c === 24) state.underline = false
    else if (c === 27) state.inverse = false
    else if (c === 29) state.strike = false
    else if (c >= 30 && c <= 37) state.fg = BASIC[c - 30]
    else if (c >= 90 && c <= 97) state.fg = BASIC[c - 90 + 8]
    else if (c === 39) state.fg = null
    else if (c >= 40 && c <= 47) state.bg = BASIC[c - 40]
    else if (c >= 100 && c <= 107) state.bg = BASIC[c - 100 + 8]
    else if (c === 49) state.bg = null
    else if (c === 38 || c === 48) {
      const [color, used] = extendedColor(codes, i + 1)
      if (color) state[c === 38 ? 'fg' : 'bg'] = color
      i += used
    }
  }
}

function styleOf(state, defaults) {
  let fg = state.fg
  let bg = state.bg
  if (state.inverse) {
    ;[fg, bg] = [bg || defaults.bg, fg || defaults.fg]
  }
  const css = []
  if (fg) css.push(`color:${fg}`)
  if (bg) css.push(`background-color:${bg}`)
  if (state.bold) css.push('font-weight:bold')
  if (state.dim) css.push('opacity:0.6')
  if (state.italic) css.push('font-style:italic')
  const lines = [state.underline && 'underline', state.strike && 'line-through'].filter(Boolean)
  if (lines.length) css.push(`text-decoration:${lines.join(' ')}`)
  return css.join(';')
}

/**
 * Convert `text` to HTML. `defaults` gives the terminal's own foreground and
 * background, used when inverse video swaps in an unset colour.
 */
export function ansiToHtml(text, defaults = { fg: '#c0caf5', bg: '#1a1b26' }) {
  const state = emptyState()
  let html = ''
  let run = ''
  const flush = () => {
    if (!run) return
    const style = styleOf(state, defaults)
    html += style ? `<span style="${style}">${escapeHtml(run)}</span>` : escapeHtml(run)
    run = ''
  }

  let i = 0
  while (i < text.length) {
    const ch = text[i]
    if (ch !== '\x1b') {
      run += ch
      i++
      continue
    }
    const next = text[i + 1]
    if (next === '[') {
      // CSI: parameters, then a final byte in @..~
      let j = i + 2
      while (j < text.length && !(text.charCodeAt(j) >= 0x40 && text.charCodeAt(j) <= 0x7e)) j++
      const params = text.slice(i + 2, j)
      if (text[j] === 'm' && /^[\d;]*$/.test(params)) {
        flush()
        applySgr(state, params)
      }
      i = j + 1
    } else if (next === ']') {
      // OSC: ends with BEL or ESC \
      let j = i + 2
      while (j < text.length && text[j] !== '\x07' && !(text[j] === '\x1b' && text[j + 1] === '\\')) j++
      i = text[j] === '\x07' ? j + 1 : j + 2
    } else {
      i += 2
    }
  }
  flush()
  return html
}

/** `text` without escape sequences, for comparing against plain output. */
export function stripAnsi(text) {
  return text.replace(/\x1b\[[0-9;?]*[@-~]/g, '').replace(/\x1b\][^\x07\x1b]*(\x07|\x1b\\)/g, '')
}
