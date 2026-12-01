<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import { session, get, toast } from '../api'
import { t } from '../i18n'
// Loaded only on this page.
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import xtermCss from '@xterm/xterm/css/xterm.css' with { type: 'text' }

const route = useRoute()
const router = useRouter()
const el = ref<HTMLDivElement>()
const status = ref<'connecting' | 'open' | 'closed'>('connecting')
const servers = ref<{ id: string; name: string }[]>([])
const isAdmin = computed(() => session.user?.role === 'admin')
const target = ref(String(route.query.target || (isAdmin.value ? 'root' : 'self')))
let term: Terminal | null = null
let fit: FitAddon | null = null
let ws: WebSocket | null = null
let ro: ResizeObserver | null = null

if (!document.getElementById('xterm-css')) {
  const s = document.createElement('style')
  s.id = 'xterm-css'
  s.textContent = xtermCss as unknown as string
  document.head.appendChild(s)
}

// The terminal is dark by default, whatever the panel theme; the toolbar can switch it to light.
const store = {
  get(k: string) { try { return localStorage.getItem(k) } catch { return null } },
  set(k: string, v: string) { try { localStorage.setItem(k, v) } catch {} },
}
const light = ref(store.get('lp.term.light') === '1')
const fontSize = ref(Math.min(24, Math.max(10, Number(store.get('lp.term.font')) || 14)))
const themes = {
  dark: { background: '#161616', foreground: '#f4f4f4', cursor: '#78a9ff', selectionBackground: '#0f62fe66' },
  light: { background: '#ffffff', foreground: '#161616', cursor: '#0f62fe', selectionBackground: '#0f62fe33' },
}
const theme = () => (light.value ? themes.light : themes.dark)
const root = ref<HTMLDivElement>()
const full = ref(false)
const menuOpen = ref(false)
const pasteText = ref<string | null>(null)
const pasteLines = computed(() => (pasteText.value ?? '').split(/\r\n|\r|\n/).length)

function connect() {
  ws?.close()
  term?.reset()
  status.value = 'connecting'
  const proto = location.protocol === 'https:' ? 'wss' : 'ws'
  const q = new URLSearchParams({ target: target.value, cols: String(term!.cols), rows: String(term!.rows) })
  ws = new WebSocket(`${proto}://${location.host}/api/terminal?${q}`)
  ws.binaryType = 'arraybuffer'
  ws.onopen = () => {
    status.value = 'open'
    term!.focus()
  }
  ws.onmessage = (e) => term!.write(typeof e.data === 'string' ? e.data : new Uint8Array(e.data))
  ws.onclose = () => {
    status.value = 'closed'
    term?.write(`\r\n\x1b[90m${t('Session ended.')}\x1b[0m\r\n`)
  }
}

function sendSize() {
  if (ws?.readyState === WebSocket.OPEN && term) ws.send(JSON.stringify({ cols: term.cols, rows: term.rows }))
}

onMounted(async () => {
  if (!isAdmin.value) {
    // The account's VPS servers, when the VPS addon gives it any.
    if (session.pages.some((p: any) => p.addon === 'vps')) {
      try {
        const rows = await get('/pages/vps/vps')
        servers.value = (rows || []).map((r: any) => ({ id: r.id, name: r.name || r.id }))
      } catch {}
    }
  }
  await nextTick()
  term = new Terminal({
    fontFamily: "'IBM Plex Mono', ui-monospace, Menlo, Consolas, monospace",
    fontSize: fontSize.value,
    cursorBlink: true,
    scrollback: 5000,
    theme: theme(),
  })
  fit = new FitAddon()
  term.loadAddon(fit)
  term.open(el.value!)
  fit.fit()
  const enc = new TextEncoder()
  term.onData((d) => ws?.readyState === WebSocket.OPEN && ws.send(enc.encode(d)))
  term.onResize(sendSize)
  ro = new ResizeObserver(() => fit?.fit())
  ro.observe(el.value!)
  document.addEventListener('fullscreenchange', onFsChange)
  window.addEventListener('keydown', onKey)
  document.addEventListener('mousedown', onDoc)
  connect()
})

watch(light, (v) => {
  store.set('lp.term.light', v ? '1' : '0')
  if (term) term.options.theme = theme()
})

const refit = async () => { await nextTick(); fit?.fit() }

function onFsChange() {
  full.value = document.fullscreenElement === root.value
  refit()
}
function onKey(e: KeyboardEvent) {
  // The CSS fallback has no browser Esc handling.
  if (e.key === 'Escape' && full.value && !document.fullscreenElement && pasteText.value === null) toggleFull()
}
function onDoc(e: MouseEvent) {
  if (!(e.target as HTMLElement).closest('.menu-wrap')) menuOpen.value = false
}

async function toggleFull() {
  if (document.fullscreenElement) { await document.exitFullscreen().catch(() => {}); return }
  if (full.value) { full.value = false; refit(); term?.focus(); return }
  full.value = true
  try { await root.value!.requestFullscreen() } catch { /* the CSS fallback stays */ }
  refit()
  term?.focus()
}

function bufferText() {
  const b = term!.buffer.active
  const out: string[] = []
  for (let i = 0; i < b.length; i++) {
    const l = b.getLine(i)
    if (!l) continue
    const txt = l.translateToString(true)
    if (l.isWrapped && out.length) out[out.length - 1] += txt
    else out.push(txt)
  }
  while (out.length && !out[out.length - 1].trim()) out.pop()
  return out.join('\n')
}

async function copy() {
  if (!term) return
  const text = term.hasSelection() ? term.getSelection() : bufferText()
  try {
    await navigator.clipboard.writeText(text)
    toast('Copied')
  } catch {
    toast('Could not copy. Select the text and press Ctrl+Shift+C.', 'error')
  }
  term.focus()
}

async function paste() {
  try {
    const text = await navigator.clipboard.readText()
    if (!text) { toast('The clipboard is empty.', 'error'); return }
    pasteText.value = text
  } catch {
    toast('The browser blocked clipboard access. Click in the terminal and press Ctrl+Shift+V to paste.', 'error')
  }
}
function confirmPaste() {
  const text = pasteText.value
  pasteText.value = null
  if (text) term?.paste(text)
  term?.focus()
}
function cancelPaste() {
  pasteText.value = null
  term?.focus()
}

function more(fn: () => void) {
  menuOpen.value = false
  fn()
  term?.focus()
}
function clearScreen() { term?.clear() }
function resetTerm() { term?.reset() }
function setFont(d: number) {
  fontSize.value = Math.min(24, Math.max(10, fontSize.value + d))
  store.set('lp.term.font', String(fontSize.value))
  if (term) term.options.fontSize = fontSize.value
  refit()
}
function download() {
  const url = URL.createObjectURL(new Blob([bufferText() + '\n'], { type: 'text/plain' }))
  const a = document.createElement('a')
  a.href = url
  a.download = `terminal-${new Date().toISOString().slice(0, 19).replace(/[:T]/g, '-')}.txt`
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 1000)
}

watch(target, (v) => {
  router.replace({ query: { target: v } })
  connect()
})

onBeforeUnmount(() => {
  document.removeEventListener('fullscreenchange', onFsChange)
  window.removeEventListener('keydown', onKey)
  document.removeEventListener('mousedown', onDoc)
  if (document.fullscreenElement === root.value) document.exitFullscreen().catch(() => {})
  ro?.disconnect()
  ws?.close()
  term?.dispose()
})
</script>

<template>
  <div ref="root" class="term-root" :class="{ full }">
  <div class="page-head">
    <div>
      <div class="term-title">
        <h1>{{ $t('Terminal') }}</h1>
        <span class="term-status" :class="status">{{ $t(status === 'open' ? 'Connected' : status === 'connecting' ? 'Connecting…' : 'Disconnected') }}</span>
      </div>
      <p>{{ isAdmin ? $t('A root shell on this server. Everything you type runs as root.') : target === 'self' ? $t('A shell in your account, as your own user, with your limits.') : $t('A root shell inside your server.') }}</p>
    </div>
    <div class="row">
      <select v-if="!isAdmin && servers.length" v-model="target" style="width: auto">
        <option value="self">{{ $t('This account') }}</option>
        <option v-for="s in servers" :key="s.id" :value="`vps:${s.id}`">{{ $t('Server {0}', [s.name]) }}</option>
      </select>
      <div class="term-tools">
        <button class="btn ghost icon sm" :title="$t(light ? 'Dark terminal' : 'Light terminal')" :aria-label="$t(light ? 'Dark terminal' : 'Light terminal')" @click="light = !light"><Icon :name="light ? 'moon' : 'sun'" /></button>
        <button class="btn ghost icon sm" :title="$t('Copy selection or all output')" :aria-label="$t('Copy selection or all output')" @click="copy"><Icon name="copy" /></button>
        <button class="btn ghost icon sm" :title="$t('Paste from clipboard')" :aria-label="$t('Paste from clipboard')" @click="paste"><Icon name="paste" /></button>
        <button class="btn ghost icon sm" :title="$t(full ? 'Exit full screen' : 'Full screen')" :aria-label="$t(full ? 'Exit full screen' : 'Full screen')" @click="toggleFull"><Icon :name="full ? 'shrink' : 'expand'" /></button>
        <div class="menu-wrap">
          <button class="btn ghost icon sm" :title="$t('More')" :aria-label="$t('More')" aria-haspopup="menu" :aria-expanded="menuOpen" @click="menuOpen = !menuOpen"><Icon name="more" /></button>
          <div v-if="menuOpen" class="menu term-menu" role="menu">
            <button role="menuitem" @click="more(clearScreen)"><Icon name="trash" />{{ $t('Clear screen') }}</button>
            <button role="menuitem" @click="more(resetTerm)"><Icon name="refresh" />{{ $t('Reset terminal') }}</button>
            <button role="menuitem" :disabled="fontSize >= 24" @click="setFont(1)"><Icon name="plus" />{{ $t('Larger font') }}</button>
            <button role="menuitem" :disabled="fontSize <= 10" @click="setFont(-1)"><Icon name="minus" />{{ $t('Smaller font') }}<span class="term-size">{{ fontSize }}px</span></button>
            <button role="menuitem" @click="more(download)"><Icon name="download" />{{ $t('Download output as .txt') }}</button>
            <button role="menuitem" @click="more(connect)"><Icon name="refresh" />{{ $t('Reconnect') }}</button>
          </div>
        </div>
      </div>
      <button class="btn" @click="connect"><Icon name="refresh" />{{ $t('Reconnect') }}</button>
    </div>
  </div>
  <div class="term-frame" :style="{ '--term-bg': theme().background }"><div ref="el" class="term" /></div>
  <Modal v-if="pasteText !== null" title="Paste into the terminal?" @close="cancelPaste">
    <p class="term-warn">{{ $t('Pasted text runs as commands in this shell. Check it before you continue.') }}</p>
    <div v-if="pasteLines > 1" class="term-multi">{{ $t('{0} lines: each line runs as a command', [pasteLines]) }}</div>
    <div v-else class="term-count">{{ $t('{0} line', [pasteLines]) }}</div>
    <pre class="term-preview">{{ pasteText }}</pre>
    <template #foot>
      <button class="btn" @click="cancelPaste">{{ $t('Cancel') }}</button>
      <button class="btn primary" @click="confirmPaste">{{ $t('Paste') }}</button>
    </template>
  </Modal>
  </div>
</template>
