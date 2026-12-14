// Running tasks (for the header) and long requests the person can stop.
import { createMutable } from 'solid-js/store'

export const tasks = createMutable<{ running: { id: number; title: string; created_at: number; created_by: string }[] }>({ running: [] })

let polling = 0
let watching = false
export async function refreshRunning() {
  try {
    const r = await fetch('/api/tasks/running', { headers: { 'X-LP': '1' }, credentials: 'same-origin' })
    if (r.ok) tasks.running = await r.json()
  } catch {}
  schedule()
}
// Every 5 s while something runs, every 30 s otherwise.
function schedule() {
  clearTimeout(polling)
  if (watching) polling = window.setTimeout(refreshRunning, tasks.running.length ? 5000 : 30000)
}

/** Everyone sees their running tasks (the admin: all of them) in the menu. */
export function watchTasks(on: boolean) {
  watching = on
  clearTimeout(polling)
  tasks.running = []
  if (on) refreshRunning()
}

export async function stopTask(id: number) {
  const r = await fetch(`/api/tasks/${id}/cancel`, { method: 'POST', headers: { 'X-LP': '1' }, credentials: 'same-origin' })
  const j = await r.json().catch(() => ({}))
  await refreshRunning()
  if (!r.ok) throw new Error(j.error || 'Could not stop it')
}

// Changes (not reads) that take more than a few seconds show "Working…" with a Stop
// button. Stopping cancels the request; the server then stops what it was running.
export const work = createMutable<{ slow: boolean; label: string }>({ slow: false, label: '' })
const live = new Set<AbortController>()
let slowTimer = 0

export function track(method: string, path: string): AbortController | null {
  if (method === 'GET' || path.startsWith('/auth') || path.startsWith('/tasks')) return null
  const c = new AbortController()
  live.add(c)
  clearTimeout(slowTimer)
  slowTimer = window.setTimeout(() => {
    if (live.size) {
      work.slow = true
      work.label = path
    }
  }, 3000)
  return c
}

export function untrack(c: AbortController | null) {
  if (!c) return
  live.delete(c)
  if (!live.size) {
    clearTimeout(slowTimer)
    work.slow = false
  }
}

export function stopAll() {
  for (const c of live) c.abort()
  live.clear()
  work.slow = false
}
