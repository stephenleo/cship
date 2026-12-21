<script setup>
// Browser playground for docs/playground.md: edits a cship config and renders
// it with the WebAssembly build of the renderer (wasm/, built by wasm/build.sh
// into docs/.vitepress/wasm/). The module is loaded on mount, so only this
// page downloads it.
import { ref, computed, watch, onMounted, onBeforeUnmount } from 'vue'
import { ansiToHtml } from './ansi-to-html.js'
import sampleFull from '../../../../tests/fixtures/sample_input_full.json?raw'
import sampleMinimal from '../../../../tests/fixtures/sample_input_minimal.json?raw'
import sampleContextWarn from '../../../../tests/fixtures/context_warn.json?raw'
import sampleContextHigh from '../../../../tests/fixtures/context_high.json?raw'

// Resolves to {} when the wasm output has not been built, so the docs still
// build without it and the page says how to build it.
const wasmLoaders = import.meta.glob('../../wasm/cship_wasm.js')

const SAMPLES = [
  { id: 'full', label: 'Full session (every field)', json: sampleFull },
  { id: 'minimal', label: 'Minimal session (model and cost)', json: sampleMinimal },
  { id: 'context-warn', label: 'Context 75% full, $1.20 spent', json: sampleContextWarn },
  { id: 'context-high', label: 'Context 90% full, $2.50 spent', json: sampleContextHigh },
]
const DEFAULT_PRESET = 'hero'
const DEFAULT_WIDTH = 100

const status = ref('loading') // loading | ready | missing | failed
const loadError = ref('')
const version = ref('')
const presets = ref([])
const config = ref('')
const sampleId = ref(SAMPLES[0].id)
const stdin = ref(SAMPLES[0].json)
const width = ref(DEFAULT_WIDTH)
const output = ref('')
const renderError = ref('')
// Kept apart from renderError, which every successful render clears.
const linkError = ref('')
const shareUrl = ref('')
const copied = ref(false)

let wasm = null

const sample = computed(() => SAMPLES.find((s) => s.id === sampleId.value) || SAMPLES[0])
const stdinEdited = computed(() => stdin.value !== sample.value.json)
const matchingPreset = computed(
  () => presets.value.find((p) => p.toml === config.value)?.name || '',
)
const outputHtml = computed(() => ansiToHtml(output.value))

function choosePreset(event) {
  const preset = presets.value.find((p) => p.name === event.target.value)
  if (preset) config.value = preset.toml
}

function chooseSample(event) {
  if (event?.target?.value) sampleId.value = event.target.value
  stdin.value = sample.value.json
}

function render() {
  if (!wasm) return
  const cols = Number(width.value)
  try {
    output.value = wasm.render(
      stdin.value,
      config.value,
      Number.isInteger(cols) && cols > 0 && cols < 65536 ? cols : undefined,
    )
    renderError.value = ''
  } catch (e) {
    output.value = ''
    renderError.value = e instanceof Error ? e.message : String(e)
  }
}

watch([config, stdin, width], render)
watch([config, stdin, width, sampleId], () => {
  shareUrl.value = ''
  copied.value = false
})

// Share links keep everything in the URL fragment, so nothing reaches a server.
function toBase64Url(text) {
  let binary = ''
  for (const byte of new TextEncoder().encode(text)) binary += String.fromCharCode(byte)
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

function fromBase64Url(value) {
  let b64 = value.replace(/-/g, '+').replace(/_/g, '/')
  while (b64.length % 4) b64 += '='
  const binary = atob(b64)
  return new TextDecoder().decode(Uint8Array.from(binary, (c) => c.charCodeAt(0)))
}

function buildFragment() {
  const params = new URLSearchParams()
  params.set('sample', sampleId.value)
  if (stdinEdited.value) params.set('stdin', toBase64Url(stdin.value))
  if (Number(width.value) !== DEFAULT_WIDTH) params.set('width', String(width.value))
  params.set('config', toBase64Url(config.value))
  return params.toString()
}

// Returns true when the fragment carried a config.
function readFragment() {
  linkError.value = ''
  const params = new URLSearchParams(window.location.hash.slice(1))
  if (params.has('sample') && SAMPLES.some((s) => s.id === params.get('sample'))) {
    sampleId.value = params.get('sample')
    stdin.value = sample.value.json
  }
  try {
    if (params.has('stdin')) stdin.value = fromBase64Url(params.get('stdin'))
    if (params.has('width')) width.value = Number(params.get('width')) || DEFAULT_WIDTH
    if (params.has('config')) {
      config.value = fromBase64Url(params.get('config'))
      return true
    }
  } catch {
    linkError.value = 'This share link is damaged and could not be decoded, so the default config is shown.'
  }
  return false
}

async function copyLink() {
  const url = `${window.location.origin}${window.location.pathname}#${buildFragment()}`
  history.replaceState(null, '', url)
  shareUrl.value = url
  try {
    await navigator.clipboard.writeText(url)
    copied.value = true
  } catch {
    // No clipboard permission: the link is shown below to copy by hand.
    copied.value = false
  }
}

function onHashChange() {
  if (readFragment()) render()
}

onMounted(async () => {
  const fromLink = readFragment()
  window.addEventListener('hashchange', onHashChange)

  const load = wasmLoaders['../../wasm/cship_wasm.js']
  if (!load) {
    status.value = 'missing'
    return
  }
  try {
    const mod = await load()
    await mod.default()
    wasm = mod
    version.value = mod.version()
    presets.value = JSON.parse(mod.presets())
    if (!fromLink) {
      const preset = presets.value.find((p) => p.name === DEFAULT_PRESET) || presets.value[0]
      config.value = preset ? preset.toml : ''
    }
    status.value = 'ready'
    render()
  } catch (e) {
    status.value = 'failed'
    loadError.value = e instanceof Error ? e.message : String(e)
  }
})

onBeforeUnmount(() => window.removeEventListener('hashchange', onHashChange))
</script>

<template>
  <div class="playground">
    <div class="controls">
      <label>
        <span>Preset</span>
        <select :value="matchingPreset" :disabled="status !== 'ready'" @change="choosePreset">
          <option v-if="!matchingPreset" value="">Custom config</option>
          <option v-for="p in presets" :key="p.name" :value="p.name" :title="p.description">
            {{ p.name }}
          </option>
        </select>
      </label>
      <label>
        <span>Session JSON</span>
        <select :value="sampleId" @change="chooseSample">
          <option v-for="s in SAMPLES" :key="s.id" :value="s.id">{{ s.label }}</option>
        </select>
      </label>
      <label class="width">
        <span>Width</span>
        <input v-model.number="width" type="number" min="20" max="400" />
      </label>
      <button type="button" class="copy" :disabled="status !== 'ready'" @click="copyLink">
        {{ copied ? 'Link copied' : 'Copy link' }}
      </button>
    </div>

    <input
      v-if="shareUrl && !copied"
      class="share-url"
      :value="shareUrl"
      readonly
      aria-label="Share link"
      @focus="$event.target.select()"
    />

    <p v-if="linkError" class="error" data-testid="link-error">{{ linkError }}</p>

    <div class="terminal" data-testid="terminal">
      <div class="terminal-bar" aria-hidden="true">
        <span></span><span></span><span></span>
        <em v-if="version">cship {{ version }} (wasm)</em>
      </div>
      <p v-if="status === 'loading'" class="note">Loading the renderer…</p>
      <p v-else-if="status === 'missing'" class="note">
        The WebAssembly renderer is not built. Run <code>wasm/build.sh</code> from the repository
        root, then rebuild the docs.
      </p>
      <p v-else-if="status === 'failed'" class="error">The renderer failed to load: {{ loadError }}</p>
      <p v-else-if="renderError" class="error">{{ renderError }}</p>
      <pre v-else-if="output" class="output" data-testid="output" v-html="outputHtml"></pre>
      <p v-else class="note">This config renders nothing for this session.</p>
    </div>

    <label class="editor">
      <span>Config (<code>cship.toml</code>, or the <code>[cship]</code> part of <code>starship.toml</code>)</span>
      <textarea
        v-model="config"
        data-testid="config"
        spellcheck="false"
        autocapitalize="off"
        autocomplete="off"
        rows="22"
      ></textarea>
    </label>

    <details class="stdin">
      <summary>
        Session JSON sent on stdin<span v-if="stdinEdited"> (edited)</span>
      </summary>
      <textarea v-model="stdin" spellcheck="false" rows="16" aria-label="Session JSON"></textarea>
      <button v-if="stdinEdited" type="button" class="reset" @click="chooseSample()">
        Reset to the sample
      </button>
    </details>
  </div>
</template>

<style scoped>
.playground {
  margin-top: 24px;
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.controls {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  align-items: flex-end;
}

label span {
  display: block;
  font-size: 13px;
  color: var(--vp-c-text-2);
  margin-bottom: 4px;
}

select,
input,
textarea {
  border: 1px solid var(--vp-c-divider);
  border-radius: 6px;
  background: var(--vp-c-bg-soft);
  color: var(--vp-c-text-1);
  font-size: 14px;
}

select,
input {
  height: 36px;
  padding: 0 8px;
}

.width input {
  width: 80px;
}

button {
  height: 36px;
  padding: 0 14px;
  border-radius: 6px;
  border: 1px solid var(--vp-c-brand-1);
  color: var(--vp-c-brand-1);
  font-weight: 500;
  font-size: 14px;
}

button:hover:not(:disabled) {
  background: var(--vp-c-brand-soft);
}

button:disabled {
  opacity: 0.5;
}

.share-url {
  width: 100%;
  font-family: var(--vp-font-family-mono);
  font-size: 12px;
}

.terminal {
  background: #1a1b26;
  color: #c0caf5;
  border-radius: 10px;
  padding: 0 0 4px;
  box-shadow: 0 4px 16px rgba(0, 0, 0, 0.25);
  overflow: hidden;
}

.terminal-bar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 10px 14px;
  background: #16161e;
}

.terminal-bar span {
  width: 11px;
  height: 11px;
  border-radius: 50%;
  background: #414868;
}

.terminal-bar em {
  margin-left: auto;
  font-style: normal;
  font-size: 12px;
  color: #565f89;
}

.output,
.terminal .note,
.terminal .error {
  margin: 0;
  padding: 14px 16px;
  font-family: var(--vp-font-family-mono);
  font-size: 14px;
  line-height: 1.6;
}

.output {
  white-space: pre;
  overflow-x: auto;
  background: transparent;
}

.terminal .note {
  color: #9aa5ce;
}

.terminal .note code {
  color: #c0caf5;
}

.terminal .error {
  color: #f7768e;
  white-space: pre-wrap;
}

.editor textarea,
.stdin textarea {
  display: block;
  width: 100%;
  padding: 12px;
  font-family: var(--vp-font-family-mono);
  font-size: 13px;
  line-height: 1.5;
  resize: vertical;
  tab-size: 2;
}

.stdin summary {
  cursor: pointer;
  color: var(--vp-c-text-2);
  font-size: 14px;
  margin-bottom: 8px;
}

.reset {
  margin-top: 8px;
}
</style>
