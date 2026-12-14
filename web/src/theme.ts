// Light, dark, or the system's choice (empty). Kept per browser.
import { createSignal, onCleanup } from 'solid-js'

const KEY = 'lp-theme'
const media = typeof matchMedia === 'function' ? matchMedia('(prefers-color-scheme: dark)') : null

function saved(): string {
  try { return localStorage.getItem(KEY) || '' } catch { return '' }
}

const [theme, setTheme] = createSignal(saved())
const [dark, setDark] = createSignal(false)
export { theme }
/** Whether the dark theme is on screen now. */
export const isDark = dark

function apply() {
  const t = theme()
  if (t) document.documentElement.dataset.theme = t
  else delete document.documentElement.dataset.theme
  setDark(t ? t === 'dark' : !!media?.matches)
}

/** Switches between light and dark (starting from what is on screen now). */
export function toggleTheme() {
  setTheme(dark() ? 'light' : 'dark')
  try { localStorage.setItem(KEY, theme()) } catch {}
  apply()
}

media?.addEventListener?.('change', apply)
apply()

// The sidebar: kept open, or automatic (a rail of icons that opens on hover).
const SIDE = 'lp-sidebar'
function sideSaved(): boolean {
  try { return localStorage.getItem(SIDE) === 'auto' } catch { return false }
}
const [auto, setAuto] = createSignal(sideSaved())
export const autoSidebar = auto
export function toggleSidebar() {
  setAuto(!auto())
  try { localStorage.setItem(SIDE, auto() ? 'auto' : 'open') } catch {}
}

/** use:thumb keeps the sliding thumb of a .tabs pill under its selected button. */
function place(el: HTMLElement) {
  const on = el.querySelector<HTMLElement>('button.on')
  if (!on) { el.classList.remove('thumb'); return }
  el.style.setProperty('--thumb-x', on.offsetLeft + 'px')
  el.style.setProperty('--thumb-w', on.offsetWidth + 'px')
  el.classList.add('thumb')
}
export function thumb(el: HTMLElement) {
  queueMicrotask(() => place(el))
  const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(() => place(el)) : null
  ro?.observe(el)
  // the selected button changes: its class moves
  const mo = new MutationObserver((rs) => { if (rs.some((r) => r.target !== el)) place(el) })
  mo.observe(el, { subtree: true, attributes: true, attributeFilter: ['class'], childList: true })
  onCleanup(() => { ro?.disconnect(); mo.disconnect() })
}

declare module 'solid-js' {
  namespace JSX {
    interface Directives {
      thumb: true
    }
  }
}
