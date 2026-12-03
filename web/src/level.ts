import { ref, computed } from 'vue'
import { session, post, attempt, loadSession } from './api'
import type { Router } from 'vue-router'

// The header level switch: a manager (admin or reseller) and their personal hosting account.
export const creating = ref(false)
/** The manager's own level: the signed-in role, or the impersonator's while switched. */
export const managerRole = computed(() => (session.switched ? session.impersonator?.role : session.user?.role) || 'admin')
export const showSwitch = computed(() => !!session.user && (session.switched || session.user.role === 'admin' || session.user.role === 'reseller'))

export async function goUser(router: Router) {
  if (session.switched) return
  if (!session.personal) { creating.value = true; return }
  if (await attempt(() => post('/auth/switch'))) { await loadSession(); router.push('/') }
}
export async function goManager(router: Router) {
  if (!session.switched) return
  if (await attempt(() => post('/auth/return'))) { await loadSession(); router.push('/') }
}
