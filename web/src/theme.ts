// Light, dark, or the system's choice (empty). Kept per browser.
import { ref } from 'vue'

const KEY = 'lp-theme'
const media = typeof matchMedia === 'function' ? matchMedia('(prefers-color-scheme: dark)') : null

function saved(): string {
  try { return localStorage.getItem(KEY) || '' } catch { return '' }
}

export const theme = ref(saved())
export const isDark = ref(false)

function apply() {
  const t = theme.value
  if (t) document.documentElement.dataset.theme = t
  else delete document.documentElement.dataset.theme
  isDark.value = t ? t === 'dark' : !!media?.matches
}

/** Switches between light and dark (starting from what is on screen now). */
export function toggleTheme() {
  theme.value = isDark.value ? 'light' : 'dark'
  try { localStorage.setItem(KEY, theme.value) } catch {}
  apply()
}

media?.addEventListener?.('change', apply)
apply()

// The sidebar: kept open, or automatic (a rail of icons that opens on hover).
const SIDE = 'lp-sidebar'
function sideSaved(): boolean {
  try { return localStorage.getItem(SIDE) === 'auto' } catch { return false }
}
export const autoSidebar = ref(sideSaved())
export function toggleSidebar() {
  autoSidebar.value = !autoSidebar.value
  try { localStorage.setItem(SIDE, autoSidebar.value ? 'auto' : 'open') } catch {}
}

/** v-thumb: keeps the sliding thumb of a .tabs pill under its selected button. */
function place(el: HTMLElement) {
  const on = el.querySelector<HTMLElement>('button.on')
  if (!on) { el.classList.remove('thumb'); return }
  el.style.setProperty('--thumb-x', on.offsetLeft + 'px')
  el.style.setProperty('--thumb-w', on.offsetWidth + 'px')
  el.classList.add('thumb')
}
export const thumb = {
  mounted(el: HTMLElement & { _ro?: ResizeObserver }) {
    place(el)
    if (typeof ResizeObserver === 'function') { el._ro = new ResizeObserver(() => place(el)); el._ro.observe(el) }
  },
  updated(el: HTMLElement) { place(el) },
  unmounted(el: HTMLElement & { _ro?: ResizeObserver }) { el._ro?.disconnect() },
}
