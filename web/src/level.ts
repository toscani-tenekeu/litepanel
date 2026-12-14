import { createSignal } from 'solid-js'
import { session, post, attempt } from './api'

// The header level switch: a manager (admin or reseller) and their personal hosting account.
export const [creating, setCreating] = createSignal(false)
/** The manager's own level: the signed-in role, or the impersonator's while switched. */
export const managerRole = () => (session.switched ? session.impersonator?.role : session.user?.role) || 'admin'
export const showSwitch = () => !!session.user && (!!session.switched || session.user.role === 'admin' || session.user.role === 'reseller')

export async function goUser() {
  if (session.switched) return
  if (!session.personal) { setCreating(true); return }
  if (await attempt(() => post('/auth/switch'))) window.location.assign('/')
}
export async function goManager() {
  if (!session.switched) return
  if (await attempt(() => post('/auth/return'))) window.location.assign('/')
}
