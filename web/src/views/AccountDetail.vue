<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import FeaturePicker from '../components/FeaturePicker.vue'
import Meter from '../components/Meter.vue'
import { t } from '../i18n'
import { session, get, post, patch, del, attempt, confirmAction, loadSession, toast, date, mb, limit } from '../api'

const route = useRoute()
const router = useRouter()
const id = Number(route.params.id)
const a = ref<any>(null)
const packages = ref<any[]>([])
const email = ref('')
const password = ref('')
const pkg = ref<number | null>(null)
const domains = ref<any[]>([])
const features = ref<any[]>([])
const off = ref<string[]>([])
const busy = ref(false)
const canLoginAs = computed(() => session.user?.role !== 'reseller' || session.policies?.reseller_login_as !== false)

async function load() {
  const [acc, pk, ds, fe] = await Promise.all([get(`/accounts/${id}`), get('/packages'), get('/domains'), get('/packages/features').catch(() => [])])
  features.value = fe
  off.value = [...(acc.off || [])]
  a.value = acc
  packages.value = pk
  domains.value = ds.filter((d: any) => d.user_id === id)
  email.value = acc.email
  pkg.value = acc.package_id
}
onMounted(load)

const choices = computed(() =>
  packages.value.filter((p) => a.value && p.kind === a.value.role && (session.user?.role === 'admin' ? p.owner_id == null : true)),
)
const used = (n: number) => (n ? mb(n) : '0 MB')
const L = computed(() => a.value?.package_limits)

async function save() {
  let r: any
  const body: any = { email: email.value }
  if (password.value) body.password = password.value
  if (pkg.value !== a.value.package_id) body.package_id = pkg.value
  if (a.value.role === 'user') body.off = off.value
  busy.value = true
  const okd = await attempt(async () => (r = await patch(`/accounts/${id}`, body)), 'Saved')
  busy.value = false
  if (okd) {
    if (r.warning) toast(r.warning, 'error')
    password.value = ''
    load()
  }
}

async function toggle() {
  const s = a.value.status === 'active'
  if (s && !(await confirmAction('Suspend account', t('Suspend {0}? They cannot sign in and their processes stop.', [a.value.username]) + (a.value.role === 'reseller' ? ' ' + t('All accounts of this reseller are suspended too.') : ''), 'Suspend'))) return
  if (await attempt(() => post(`/accounts/${id}/${s ? 'suspend' : 'unsuspend'}`), s ? 'Account suspended' : 'Account active again')) load()
}

async function remove() {
  if (!(await confirmAction('Delete account', t('Delete {0} and all its files and domains? This cannot be undone.', [a.value.username]), 'Delete'))) return
  if (await attempt(() => del(`/accounts/${id}`), 'Account deleted')) router.push('/accounts')
}

async function loginAs() {
  if (!(await confirmAction('Log in as', t("Open {0}'s panel? You act as this account (it is recorded in Activity) until you go back.", [a.value.username]), 'Log in as'))) return
  if (await attempt(() => post(`/accounts/${id}/login-as`))) {
    await loadSession()
    router.push('/')
  }
}
</script>

<template>
  <template v-if="a">
    <div class="page-head">
      <div>
        <div class="row"><h1>{{ a.username }}</h1>
          <span v-if="a.personal_of_name" class="badge" :title="$t('Personal account of {0}', [a.personal_of_name])">{{ $t('Personal') }}</span>
          <span class="badge" :class="a.role === 'reseller' ? 'brand' : a.role === 'admin' ? 'bad' : ''">{{ $t(a.role) }}</span>
          <span class="badge" :class="a.status === 'active' ? 'ok' : 'warn'">{{ $t(a.status) }}</span></div>
        <p>{{ $t('Created {0}', [date(a.created_at)]) }}<template v-if="a.parent">{{ ' ' + $t('by {0}', [a.parent]) }}</template><template v-if="a.system_user">{{ ' ' + $t('· Linux user {0}, home /home/{1}', [a.username, a.username]) }}</template></p>
        <p v-if="a.personal_of_name" class="muted small m0">{{ $t('Personal account of {0}', [a.personal_of_name]) }}</p>
      </div>
      <div class="row" v-if="a.id !== session.user?.id">
        <button v-if="canLoginAs" class="btn" @click="loginAs"><Icon name="login" />{{ $t('Log in as') }}</button>
        <button class="btn" @click="toggle">{{ a.status === 'active' ? $t('Suspend') : $t('Unsuspend') }}</button>
        <button class="btn danger" @click="remove"><Icon name="trash" />{{ $t('Delete') }}</button>
      </div>
    </div>

    <div class="grid g2">
      <form class="card form" @submit.prevent="save">
        <h2>{{ $t('Details') }}</h2>
        <label class="field"><span>{{ $t('Email') }}</span><input v-model="email" type="email" /></label>
        <label v-if="a.role !== 'admin'" class="field"><span>{{ $t('Package') }}</span>
          <select v-model="pkg"><option v-for="p in choices" :key="p.id" :value="p.id">{{ p.name }}</option></select>
        </label>
        <div v-if="a.role === 'user' && features.length" class="field">
          <span>{{ $t('Features') }}</span>
          <FeaturePicker v-model="off" :features="features" :locked="a.off_above" />
          <small>{{ $t('Greyed out: not in its package or above. Untick to take a feature away from this account only.') }}</small>
        </div>
        <label class="field"><span>{{ $t('New password') }}</span><input v-model="password" type="password" autocomplete="new-password" minlength="10" :placeholder="$t('Leave empty to keep')" />
          <small>{{ $t('Setting a password signs the account out everywhere.') }}</small></label>
        <div><button class="btn primary" :disabled="busy"><span v-if="busy" class="spin" />{{ $t('Save') }}</button></div>
      </form>

      <div class="card" v-if="L">
        <h2>{{ $t('Package: {0}', [L.name]) }}</h2>
        <table><tbody>
          <tr><td class="muted">{{ $t('Disk') }}</td><td>
            <template v-if="a.usage?.disk_mb != null">{{ used(a.usage.disk_mb) }} / {{ L.disk_mb ? mb(L.disk_mb) : $t('Unlimited') }}<Meter :used="a.usage.disk_mb" :total="L.disk_mb || 0" /></template>
            <template v-else>{{ mb(L.disk_mb) }}</template></td></tr>
          <tr v-if="a.usage?.inodes != null && L.inodes"><td class="muted">{{ $t('Files') }}</td><td>{{ a.usage.inodes.toLocaleString() }} / {{ L.inodes.toLocaleString() }}<Meter :used="a.usage.inodes" :total="L.inodes" /></td></tr>
          <tr><td class="muted">{{ $t('Bandwidth') }}</td><td>
            <template v-if="a.usage">{{ $t('{0} this month', [used(a.usage.bandwidth_mb)]) }} / {{ L.bandwidth_mb ? mb(L.bandwidth_mb) : $t('Unlimited') }}<Meter :used="a.usage.bandwidth_mb || 0" :total="L.bandwidth_mb || 0" /></template>
            <template v-else>{{ mb(L.bandwidth_mb) }}</template></td></tr>
          <tr><td class="muted">{{ $t('Domains / subdomains / aliases') }}</td><td>{{ limit(L.domains) }} / {{ limit(L.subdomains) }} / {{ limit(L.aliases) }}</td></tr>
          <tr><td class="muted">{{ $t('CPU / memory') }}</td><td>{{ L.cpu_pct ? L.cpu_pct + '%' : $t('Unlimited') }} / {{ mb(L.ram_mb) }}</td></tr>
          <tr v-if="a.role === 'reseller'"><td class="muted">{{ $t('Accounts') }}</td><td>{{ $t('{0} of {1}', [a.users, limit(L.max_users)]) }}</td></tr>
        </tbody></table>
      </div>
    </div>

    <div v-if="a.role === 'user'" class="card flush mt-4">
      <div class="card-head"><h2>{{ $t('Domains') }}</h2><span class="muted small">{{ domains.length }}</span><button class="btn sm" @click="router.push(`/domains?new=1&user=${id}`)"><Icon name="plus" :size="15" />{{ $t('Add domain') }}</button></div>
      <table>
        <tbody>
          <tr v-for="d in domains" :key="d.id" class="pointer" @click="router.push(`/domains/${d.name}`)"><td><b>{{ d.name }}</b></td><td><span class="badge">{{ $t(d.kind) }}</span></td><td class="muted small">{{ date(d.created_at) }}</td></tr>
        </tbody>
      </table>
      <div v-if="!domains.length" class="empty">{{ $t('No domains yet.') }}</div>
    </div>
  </template>
</template>
