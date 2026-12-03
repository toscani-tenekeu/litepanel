import { ref, computed } from 'vue'
import { session, post, attempt } from './api'
import type { Router } from 'vue-router'

// The header level switch: a manager (admin or reseller) and their personal hosting account.
export const creating = ref(false)
/** The manager's own level: the signed-in role, or the impersonator's while switched. */
export const managerRole = computed(() => (session.switched ? session.impersonator?.role : session.user?.role) || 'admin')
export const showSwitch = computed(() => !!session.user && (session.switched || session.user.role === 'admin' || session.user.role === 'reseller'))

export async function goUser(_router?: Router) {
  if (session.switched) return
  if (!session.personal) { creating.value = true; return }
  if (await attempt(() => post('/auth/switch'))) window.location.assign('/')
}
export async function goManager(_router?: Router) {
  if (!session.switched) return
  if (await attempt(() => post('/auth/return'))) window.location.assign('/')
}
