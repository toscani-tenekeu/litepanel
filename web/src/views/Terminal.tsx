import { createEffect, createSignal, For, on, onCleanup, onMount, Show } from 'solid-js'
import { useSearchParams } from '@solidjs/router'
import Icon from '../components/Icon'
import Modal from '../components/Modal'
import { session, get, toast } from '../api'
import { t } from '../i18n'
// Loaded only on this page; its CSS comes with it.
import { Terminal as XTerm } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import '@xterm/xterm/css/xterm.css'

// The terminal is dark by default, whatever the panel theme; the toolbar can switch it to light.
const store = {
  get(k: string) {
    try {
      return localStorage.getItem(k)
    } catch {
      return null
    }
  },
  set(k: string, v: string) {
    try {
      localStorage.setItem(k, v)
    } catch {}
  },
}
const THEMES = {
  dark: { background: '#161618', foreground: '#ededee', cursor: '#ededee', cursorAccent: '#161618', selectionBackground: '#ffffff33' },
  light: { background: '#ffffff', foreground: '#161618', cursor: '#161618', cursorAccent: '#ffffff', selectionBackground: '#16161833' },
}
const clampFont = (n: number) => Math.min(24, Math.max(10, n))

export default function Terminal() {
  const [query, setQuery] = useSearchParams()
  const isAdmin = () => session.user?.role === 'admin'
  const [status, setStatus] = createSignal<'connecting' | 'open' | 'closed'>('connecting')
  const [servers, setServers] = createSignal<{ id: string; name: string }[]>([])
  const [target, setTarget] = createSignal(String(query.target || (isAdmin() ? 'root' : 'self')))
  const [light, setLight] = createSignal(store.get('lp.term.light') === '1')
  const [fontSize, setFontSize] = createSignal(clampFont(Number(store.get('lp.term.font')) || 14))
  const [full, setFull] = createSignal(false)
  const [menuOpen, setMenuOpen] = createSignal(false)
  const [pasteText, setPasteText] = createSignal<string | null>(null)
  const pasteLines = () => (pasteText() ?? '').split(/\r\n|\r|\n/).length
  const theme = () => (light() ? THEMES.light : THEMES.dark)

  let root!: HTMLDivElement
  let el!: HTMLDivElement
  let term: XTerm | null = null
  let fit: FitAddon | null = null
  let ws: WebSocket | null = null
  let ro: ResizeObserver | null = null

  function connect() {
    if (!term) return
    ws?.close()
    term.reset()
    setStatus('connecting')
    const proto = location.protocol === 'https:' ? 'wss' : 'ws'
    const q = new URLSearchParams({ target: target(), cols: String(term.cols), rows: String(term.rows) })
    const sock = new WebSocket(`${proto}://${location.host}/api/terminal?${q}`)
    ws = sock
    sock.binaryType = 'arraybuffer'
    sock.onopen = () => {
      setStatus('open')
      term?.focus()
    }
    sock.onmessage = (e) => term?.write(typeof e.data === 'string' ? e.data : new Uint8Array(e.data))
    sock.onclose = () => {
      // A reconnect closes the old socket; only the current one reports.
      if (ws !== sock) return
      setStatus('closed')
      term?.write(`\r\n\x1b[90m${t('Session ended.')}\x1b[0m\r\n`)
    }
  }
  const sendSize = () => ws?.readyState === WebSocket.OPEN && term && ws.send(JSON.stringify({ cols: term.cols, rows: term.rows }))
  const refit = () => requestAnimationFrame(() => fit?.fit())

  function onFsChange() {
    setFull(document.fullscreenElement === root)
    refit()
  }
  function onKey(e: KeyboardEvent) {
    // The CSS fallback has no browser Esc handling.
    if (e.key === 'Escape' && full() && !document.fullscreenElement && pasteText() === null) toggleFull()
  }
  function onDoc(e: MouseEvent) {
    if (!(e.target as HTMLElement).closest('.menu-wrap')) setMenuOpen(false)
  }

  onMount(async () => {
    // The account's VPS servers, when the VPS addon gives it any.
    if (!isAdmin() && session.pages.some((p: any) => p.addon === 'vps')) {
      try {
        const rows = await get('/pages/vps/vps')
        setServers((rows || []).map((r: any) => ({ id: r.id, name: r.name || r.id })))
      } catch {}
    }
    term = new XTerm({
      fontFamily: "'Martian Mono', ui-monospace, Menlo, Consolas, monospace",
      fontSize: fontSize(),
      cursorBlink: true,
      scrollback: 5000,
      theme: theme(),
    })
    fit = new FitAddon()
    term.loadAddon(fit)
    term.open(el)
    fit.fit()
    const enc = new TextEncoder()
    term.onData((d) => ws?.readyState === WebSocket.OPEN && ws.send(enc.encode(d)))
    term.onResize(sendSize)
    ro = new ResizeObserver(() => fit?.fit())
    ro.observe(el)
    document.addEventListener('fullscreenchange', onFsChange)
    window.addEventListener('keydown', onKey)
    document.addEventListener('mousedown', onDoc)
    connect()
  })

  createEffect(on(light, (v) => {
    store.set('lp.term.light', v ? '1' : '0')
    if (term) term.options.theme = theme()
  }, { defer: true }))
  createEffect(on(target, (v) => {
    setQuery({ target: v }, { replace: true })
    connect()
  }, { defer: true }))

  async function toggleFull() {
    if (document.fullscreenElement) {
      await document.exitFullscreen().catch(() => {})
      return
    }
    if (full()) {
      setFull(false)
      refit()
      term?.focus()
      return
    }
    setFull(true)
    try {
      await root.requestFullscreen()
    } catch {
      /* the CSS fallback stays */
    }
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

  async function copyOut() {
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
      if (!text) return toast('The clipboard is empty.', 'error')
      setPasteText(text)
    } catch {
      toast('The browser blocked clipboard access. Click in the terminal and press Ctrl+Shift+V to paste.', 'error')
    }
  }
  function confirmPaste() {
    const text = pasteText()
    setPasteText(null)
    if (text) term?.paste(text)
    term?.focus()
  }
  function cancelPaste() {
    setPasteText(null)
    term?.focus()
  }

  function more(fn: () => void) {
    setMenuOpen(false)
    fn()
    term?.focus()
  }
  function setFont(d: number) {
    setFontSize(clampFont(fontSize() + d))
    store.set('lp.term.font', String(fontSize()))
    if (term) term.options.fontSize = fontSize()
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

  onCleanup(() => {
    document.removeEventListener('fullscreenchange', onFsChange)
    window.removeEventListener('keydown', onKey)
    document.removeEventListener('mousedown', onDoc)
    if (document.fullscreenElement === root) document.exitFullscreen().catch(() => {})
    ro?.disconnect()
    const sock = ws
    ws = null
    sock?.close()
    term?.dispose()
  })

  const Tool = (p: { label: string; icon: string; onClick: () => void }) => (
    <button class="btn ghost icon sm" title={t(p.label)} aria-label={t(p.label)} onClick={p.onClick}><Icon name={p.icon} /></button>
  )

  return (
    <div ref={root} class="term-root" classList={{ full: full() }}>
      <div class="page-head">
        <div>
          <div class="term-title">
            <h1>{t('Terminal')}</h1>
            <span class={`term-status ${status()}`}>{t(status() === 'open' ? 'Connected' : status() === 'connecting' ? 'Connecting…' : 'Disconnected')}</span>
          </div>
          <p>{isAdmin() ? t('A root shell on this server. Everything you type runs as root.') : target() === 'self' ? t('A shell in your account, as your own user, with your limits.') : t('A root shell inside your server.')}</p>
        </div>
        <div class="row">
          <Show when={!isAdmin() && servers().length}>
            <select onChange={(e) => setTarget(e.currentTarget.value)} style={{ width: 'auto' }}>
              <option value="self" selected={target() === 'self'}>{t('This account')}</option>
              <For each={servers()}>{(sv) => <option value={`vps:${sv.id}`} selected={target() === `vps:${sv.id}`}>{t('Server {0}', [sv.name])}</option>}</For>
            </select>
          </Show>
          <div class="term-tools">
            <Tool label={light() ? 'Dark terminal' : 'Light terminal'} icon={light() ? 'moon' : 'sun'} onClick={() => setLight(!light())} />
            <Tool label="Copy selection or all output" icon="copy" onClick={copyOut} />
            <Tool label="Paste from clipboard" icon="paste" onClick={paste} />
            <Tool label={full() ? 'Exit full screen' : 'Full screen'} icon={full() ? 'shrink' : 'expand'} onClick={toggleFull} />
            <div class="menu-wrap">
              <button class="btn ghost icon sm" title={t('More')} aria-label={t('More')} aria-haspopup="menu" aria-expanded={menuOpen()} onClick={() => setMenuOpen(!menuOpen())}><Icon name="more" /></button>
              <Show when={menuOpen()}>
                <div class="menu term-menu" role="menu">
                  <button role="menuitem" onClick={() => more(() => term?.clear())}><Icon name="trash" />{t('Clear screen')}</button>
                  <button role="menuitem" onClick={() => more(() => term?.reset())}><Icon name="refresh" />{t('Reset terminal')}</button>
                  <button role="menuitem" disabled={fontSize() >= 24} onClick={() => setFont(1)}><Icon name="plus" />{t('Larger font')}</button>
                  <button role="menuitem" disabled={fontSize() <= 10} onClick={() => setFont(-1)}><Icon name="minus" />{t('Smaller font')}<span class="term-size">{fontSize()}px</span></button>
                  <button role="menuitem" onClick={() => more(download)}><Icon name="download" />{t('Download output as .txt')}</button>
                  <button role="menuitem" onClick={() => more(connect)}><Icon name="refresh" />{t('Reconnect')}</button>
                </div>
              </Show>
            </div>
          </div>
          <button class="btn" onClick={connect}><Icon name="refresh" />{t('Reconnect')}</button>
        </div>
      </div>
      <div class="term-frame" style={{ '--term-bg': theme().background }}><div ref={el} class="term" /></div>
      <Show when={pasteText() !== null}>
        <Modal title="Paste into the terminal?" onClose={cancelPaste} foot={<>
          <button class="btn" onClick={cancelPaste}>{t('Cancel')}</button>
          <button class="btn primary" onClick={confirmPaste}>{t('Paste')}</button>
        </>}>
          <p class="term-warn">{t('Pasted text runs as commands in this shell. Check it before you continue.')}</p>
          <Show when={pasteLines() > 1} fallback={<div class="term-count">{t('{0} line', [pasteLines()])}</div>}>
            <div class="term-multi">{t('{0} lines: each line runs as a command', [pasteLines()])}</div>
          </Show>
          <pre class="term-preview">{pasteText()}</pre>
        </Modal>
      </Show>
    </div>
  )
}
