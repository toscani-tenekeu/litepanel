// Running tasks (for the header) and long requests the person can stop.
import { reactive } from 'vue'

export const tasks = reactive<{ running: { id: number; title: string }[] }>({ running: [] })

let polling = 0
export async function refreshRunning() {
  try {
    const r = await fetch('/api/tasks/running', { headers: { 'X-LP': '1' }, credentials: 'same-origin' })
    if (r.ok) tasks.running = await r.json()
  } catch {}
}

/** Admins see running tasks in the header, refreshed every few seconds. */
export function watchTasks(on: boolean) {
  clearInterval(polling)
  tasks.running = []
  if (!on) return
  refreshRunning()
  polling = window.setInterval(refreshRunning, 5000)
}

// Changes (not reads) that take more than a few seconds show "Working…" with a Stop
// button. Stopping cancels the request; the server then stops what it was running.
export const work = reactive<{ slow: boolean; label: string }>({ slow: false, label: '' })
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
