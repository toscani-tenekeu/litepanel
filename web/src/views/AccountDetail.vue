<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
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

async function load() {
  const [acc, pk, ds] = await Promise.all([get(`/accounts/${id}`), get('/packages'), get('/domains')])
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
const L = computed(() => a.value?.package_limits)

async function save() {
  let r: any
  const body: any = { email: email.value }
  if (password.value) body.password = password.value
  if (pkg.value !== a.value.package_id) body.package_id = pkg.value
  if (await attempt(async () => (r = await patch(`/accounts/${id}`, body)), 'Saved')) {
    if (r.warning) toast(r.warning, 'error')
    password.value = ''
    load()
  }
}

async function toggle() {
  const s = a.value.status === 'active'
  if (s && !(await confirmAction('Suspend account', `Suspend ${a.value.username}? They cannot sign in and their processes stop.${a.value.role === 'reseller' ? ' All accounts of this reseller are suspended too.' : ''}`, 'Suspend'))) return
  if (await attempt(() => post(`/accounts/${id}/${s ? 'suspend' : 'unsuspend'}`), s ? 'Account suspended' : 'Account active again')) load()
}

async function remove() {
  if (!(await confirmAction('Delete account', `Delete ${a.value.username} and all its files and domains? This cannot be undone.`, 'Delete'))) return
  if (await attempt(() => del(`/accounts/${id}`), 'Account deleted')) router.push('/accounts')
}

async function loginAs() {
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
          <span class="badge" :class="a.role === 'reseller' ? 'brand' : a.role === 'admin' ? 'bad' : ''">{{ a.role }}</span>
          <span class="badge" :class="a.status === 'active' ? 'ok' : 'warn'">{{ a.status }}</span></div>
        <p>Created {{ date(a.created_at) }}<template v-if="a.parent"> by {{ a.parent }}</template><template v-if="a.system_user"> · Linux user {{ a.username }}, home /home/{{ a.username }}</template></p>
      </div>
      <div class="row" v-if="a.id !== session.user?.id">
        <button class="btn" @click="loginAs"><Icon name="login" />Log in as</button>
        <button class="btn" @click="toggle">{{ a.status === 'active' ? 'Suspend' : 'Unsuspend' }}</button>
        <button class="btn danger" @click="remove"><Icon name="trash" />Delete</button>
      </div>
    </div>

    <div class="grid g2">
      <form class="card form" @submit.prevent="save">
        <h2>Details</h2>
        <label class="field"><span>Email</span><input v-model="email" type="email" /></label>
        <label v-if="a.role !== 'admin'" class="field"><span>Package</span>
          <select v-model="pkg"><option v-for="p in choices" :key="p.id" :value="p.id">{{ p.name }}</option></select>
        </label>
        <label class="field"><span>New password</span><input v-model="password" type="password" autocomplete="new-password" minlength="10" placeholder="Leave empty to keep" />
          <small>Setting a password signs the account out everywhere.</small></label>
        <div><button class="btn primary">Save</button></div>
      </form>

      <div class="card" v-if="L">
        <h2>Package: {{ L.name }}</h2>
        <table><tbody>
          <tr><td class="muted">Disk</td><td>{{ mb(L.disk_mb) }}</td></tr>
          <tr><td class="muted">Bandwidth</td><td>{{ mb(L.bandwidth_mb) }}</td></tr>
          <tr><td class="muted">Domains / subdomains / aliases</td><td>{{ limit(L.domains) }} / {{ limit(L.subdomains) }} / {{ limit(L.aliases) }}</td></tr>
          <tr><td class="muted">CPU / memory</td><td>{{ L.cpu_pct ? L.cpu_pct + '%' : 'Unlimited' }} / {{ mb(L.ram_mb) }}</td></tr>
          <tr v-if="a.role === 'reseller'"><td class="muted">Accounts</td><td>{{ a.users }} of {{ limit(L.max_users) }}</td></tr>
        </tbody></table>
      </div>
    </div>

    <div v-if="a.role === 'user'" class="card flush" style="margin-top: 16px">
      <div class="card-head"><h2>Domains</h2><span class="muted small">{{ domains.length }}</span></div>
      <table>
        <tbody>
          <tr v-for="d in domains" :key="d.id"><td><b>{{ d.name }}</b></td><td><span class="badge">{{ d.kind }}</span></td><td class="muted small">{{ date(d.created_at) }}</td></tr>
        </tbody>
      </table>
      <div v-if="!domains.length" class="empty">No domains yet.</div>
    </div>
  </template>
</template>
