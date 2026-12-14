import { applyBrand } from './brand'
import { track, untrack, watchTasks } from './tasks'
import { createMutable } from 'solid-js/store'
import { useSearchParams } from '@solidjs/router'
import { t, tLines, locale, learn } from './i18n'

export interface User {
  id: number
  username: string
  email: string
  role: 'admin' | 'reseller' | 'user'
  status: string
  totp_enabled: boolean
  package_id: number | null
  system_user: boolean
  parent_id: number | null
  created_at?: number
}

export const session = createMutable<{
  user: User | null
  package: any
  impersonator: { id: number; username: string; role: string } | null
  personal?: { id: number; username: string } | null
  switched?: boolean
  hostname: string
  version: string
  loaded: boolean
  pages: any[]
  features_off?: string[]
  brand?: any
  policies?: Record<string, boolean>
  file_tools?: string[]
}>({ user: null, package: null, impersonator: null, hostname: '', version: '', loaded: false, pages: [] })

export class ApiError extends Error {
  constructor(public status: number, message: string) {
    super(message)
  }
}

/** Requests in flight, for the loading bar and page skeletons. */
export const net = createMutable({ pending: 0, orphan: 0 })

// The button that started an action shows a spinner until its requests end, everywhere,
// without each page wiring it: a click (or form submit) on a button marks it as the
// origin, and the requests started right after belong to it. A confirm dialog passes
// its origin on to its "Confirm" button's requests.
let origin: { el: HTMLButtonElement; at: number } | null = null
let confirmOrigin: HTMLButtonElement | null = null
const busyCount = new WeakMap<HTMLButtonElement, number>()
if (typeof document !== 'undefined') {
  const mark = (el: HTMLButtonElement | null) => {
    if (!el || el.closest('[data-no-busy]')) return
    // The dialog's confirm button: the action is the one asked for by the opener.
    const target = el.closest('.modal') && confirmOrigin && ask.open ? confirmOrigin : el
    origin = { el: target, at: performance.now() }
  }
  document.addEventListener('click', (e) => mark((e.target as HTMLElement).closest?.('button')), true)
  document.addEventListener('submit', (e) => mark(((e as SubmitEvent).submitter as HTMLButtonElement) || (e.target as HTMLFormElement).querySelector('button:not([type=button])')), true)
}
function claim(): HTMLButtonElement | 'orphan' | null {
  if (!origin || performance.now() - origin.at > 600) return null
  // A menu item that closed its menu: show the work in a floating pill instead.
  if (!origin.el.isConnected || origin.el.closest('[role=menu]')) { net.orphan++; return 'orphan' }
  const el = origin.el
  const n = busyCount.get(el) || 0
  busyCount.set(el, n + 1)
  if (!n) {
    el.classList.add('is-busy')
    el.setAttribute('aria-busy', 'true')
    // Pages that already show their own spinner keep it.
    if (!el.querySelector('.spin')) {
      const sp = document.createElement('span')
      sp.className = 'spin busy-spin'
      el.prepend(sp)
    }
  }
  return el
}
function release(el: HTMLButtonElement | 'orphan' | null) {
  if (!el) return
  if (el === 'orphan') { net.orphan--; return }
  const n = (busyCount.get(el) || 1) - 1
  busyCount.set(el, n)
  if (n) return
  const done = () => {
    el.classList.remove('is-busy')
    el.querySelector(':scope > .busy-spin')?.remove()
    el.removeAttribute('aria-busy')
  }
  // The page may keep it disabled while its job runs (a task it polls): keep the
  // spinner until the button can be used again.
  queueMicrotask(() => setTimeout(() => {
    if (!el.disabled || !el.isConnected) return done()
    const mo = new MutationObserver(() => { if (!el.disabled || !el.isConnected) { mo.disconnect(); done() } })
    mo.observe(el, { attributes: true, attributeFilter: ['disabled'] })
  }, 50))
}

export async function api<T = any>(method: string, path: string, body?: unknown): Promise<T> {
  net.pending++
  const btn = claim()
  try {
    return await request<T>(method, path, body)
  } finally {
    net.pending--
    release(btn)
  }
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const ctl = track(method, path)
  let res: Response
  try {
    res = await fetch('/api' + path, {
      method,
      headers: { 'X-LP': '1', ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}) },
      body: body !== undefined ? JSON.stringify(body) : undefined,
      credentials: 'same-origin',
      signal: ctl?.signal,
    })
  } catch (e: any) {
    if (e?.name === 'AbortError') throw new ApiError(499, t('Stopped.'))
    throw new ApiError(0, t('The panel could not be reached'))
  } finally {
    untrack(ctl)
  }
  let data: any = null
  try {
    data = await res.json()
  } catch {}
  if (!res.ok) {
    if (res.status === 401 && path !== '/auth/login') {
      session.user = null
      if (location.pathname !== '/login' && !location.pathname.startsWith('/setup/')) location.href = '/login'
    }
    throw new ApiError(res.status, t(data?.error || `Request failed (${res.status})`))
  }
  return data as T
}

export const get = <T = any>(p: string) => api<T>('GET', p)
export const post = <T = any>(p: string, b: unknown = {}) => api<T>('POST', p, b)
export const put = <T = any>(p: string, b: unknown = {}) => api<T>('PUT', p, b)
export const patch = <T = any>(p: string, b: unknown = {}) => api<T>('PATCH', p, b)
export const del = <T = any>(p: string) => api<T>('DELETE', p)

export async function loadSession() {
  try {
    const me = await get('/me')
    Object.assign(session, me, { loaded: true })
    applyBrand(me.brand)
    watchTasks(true)
    const pages = me.user.role !== 'reseller' ? await get('/pages').catch(() => []) : []
    learn(pages)
    session.pages = pages
  } catch {
    session.user = null
    session.loaded = true
  }
}

// ---------- formatting ----------

export function bytes(n: number): string {
  if (!n) return '0 ' + t('B')
  const u = ['B', 'KB', 'MB', 'GB', 'TB']
  const i = Math.min(u.length - 1, Math.floor(Math.log(n) / Math.log(1024)))
  return (n / 1024 ** i).toFixed(i ? 1 : 0) + ' ' + t(u[i])
}

export function mb(n: number): string {
  return n ? bytes(n * 1024 * 1024) : t('Unlimited')
}

export function limit(n: number): string {
  return n ? String(n) : t('Unlimited')
}

export function date(ts: number | null | undefined): string {
  if (!ts) return '-'
  return new Date(ts * 1000).toLocaleString(locale(), { dateStyle: 'medium', timeStyle: 'short' })
}

export function ago(ts: number): string {
  const s = Date.now() / 1000 - ts
  if (s < 60) return t('just now')
  if (s < 3600) return t('{0} min ago', [Math.floor(s / 60)])
  if (s < 86400) return t('{0} h ago', [Math.floor(s / 3600)])
  return t('{0} days ago', [Math.floor(s / 86400)])
}

export function duration(s: number): string {
  const d = Math.floor(s / 86400)
  const h = Math.floor((s % 86400) / 3600)
  const m = Math.floor((s % 3600) / 60)
  return d ? t('{0}d {1}h', [d, h]) : h ? `${h}h ${m}m` : `${m}m`
}

// ---------- toasts ----------

export const toasts = createMutable<{ id: number; text: string; kind: 'ok' | 'error' }[]>([])
let tid = 0
export function toast(text: string, kind: 'ok' | 'error' = 'ok') {
  const id = ++tid
  toasts.push({ id, text: text.includes('\n') ? tLines(text) : t(text), kind })
  setTimeout(() => { const i = toasts.findIndex((t) => t.id === id); if (i >= 0) toasts.splice(i, 1) }, kind === 'error' ? 6000 : 3000)
}

/** Runs an action, shows its error as a toast, and returns whether it worked. */
export async function attempt(fn: () => Promise<unknown>, done?: string): Promise<boolean> {
  try {
    await fn()
    if (done) toast(done)
    return true
  } catch (e: any) {
    toast(e.message || String(e), 'error')
    return false
  }
}

/** A value kept in the address (?key=value) so a filter survives a reload and can be linked.
 *  Call it in a component; returns [get, set]. */
export function inUrl<T extends string>(key: string, def: NoInfer<T>, allowed: readonly T[]): [() => T, (v: T) => void] {
  const [params, setParams] = useSearchParams()
  const get = () => {
    const raw = params[key]
    const v = String((Array.isArray(raw) ? raw[0] : raw) ?? def)
    return (allowed.includes(v as T) ? v : def) as T
  }
  const set = (n: T) => setParams({ [key]: n === def ? undefined : n }, { replace: true })
  return [get, set]
}

/** Copies text to the clipboard and says so. */
export async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text)
    toast('Copied')
  } catch {
    toast('Could not copy', 'error')
  }
}

// ---------- confirm dialog ----------

export const ask = createMutable<{ open: boolean; title: string; text: string; action: string; danger: boolean; resolve: ((v: boolean) => void) | null }>({
  open: false,
  title: '',
  text: '',
  action: '',
  danger: false,
  resolve: null,
})

/** danger (default: the action is Delete, Stop, Suspend, Remove...) paints the confirm button red; pass false for a plain one. */
export function confirmAction(title: string, text: string, action = 'Confirm', danger?: boolean): Promise<boolean> {
  danger ??= /^(delete|stop|suspend|remove|reboot|disable|turn off|replace|sign out)/i.test(action)
  confirmOrigin = origin && performance.now() - origin.at < 600 ? origin.el : null
  return new Promise((resolve) => Object.assign(ask, { open: true, title: t(title), text: t(text), action: t(action), danger, resolve }))
}

// ---------- tasks ----------

/** Polls a background task until it ends, then resolves with it. */
export async function waitTask(id: number, onTick?: (t: any) => void): Promise<any> {
  for (;;) {
    const t = await get(`/tasks/${id}`)
    onTick?.(t)
    if (t.status !== 'running' && t.status !== 'queued') return t
    await new Promise((r) => setTimeout(r, 1500))
  }
}

export function newer(a: string, b: string): boolean {
  const pa = a.split('.').map(Number)
  const pb = b.split('.').map(Number)
  for (let i = 0; i < 3; i++) if ((pa[i] || 0) !== (pb[i] || 0)) return (pa[i] || 0) > (pb[i] || 0)
  return false
}

/** A number field's value as v-model.number gave it: a number, or '' when empty. */
export const num = (v: string): any => (v === '' || isNaN(Number(v)) ? v : Number(v))
