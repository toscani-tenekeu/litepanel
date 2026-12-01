<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import { session, get } from '../api'
import { isDark } from '../theme'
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

const theme = () =>
  isDark.value
    ? { background: '#161616', foreground: '#f4f4f4', cursor: '#78a9ff', selectionBackground: '#0f62fe66' }
    : { background: '#ffffff', foreground: '#161616', cursor: '#0f62fe', selectionBackground: '#0f62fe33' }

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
    fontSize: 14,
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
  connect()
})

watch(isDark, () => term && (term.options.theme = theme()))
watch(target, (v) => {
  router.replace({ query: { target: v } })
  connect()
})

onBeforeUnmount(() => {
  ro?.disconnect()
  ws?.close()
  term?.dispose()
})
</script>

<template>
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
      <button class="btn" @click="connect"><Icon name="refresh" />{{ $t('Reconnect') }}</button>
    </div>
  </div>
  <div class="term-frame" :style="{ '--term-bg': isDark ? '#161616' : '#ffffff' }"><div ref="el" class="term" /></div>
</template>
