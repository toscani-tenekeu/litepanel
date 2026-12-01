<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import Overview from '../components/layout/Overview.vue'
import FeaturePicker from '../components/FeaturePicker.vue'
import { session, get, post, attempt, loadSession, date, confirmAction } from '../api'

const router = useRouter()
const isAdmin = computed(() => session.user?.role === 'admin')
const list = ref<any[]>([])
const packages = ref<any[]>([])
const tab = ref('all')
const q = ref('')
const show = ref(false)
const created = ref<{ username: string; password: string; warning?: string } | null>(null)
const busy = ref(false)
const form = ref({ username: '', email: '', password: '', role: 'user', package_id: null as number | null, off: [] as string[] })
const features = ref<any[]>([])
// Off for the new account whatever is ticked: its package's, and the creator's own.
const locked = computed(() => [...(packages.value.find((p) => p.id === form.value.package_id)?.off || []), ...(session.features_off || [])])
const canLoginAs = computed(() => session.user?.role !== 'reseller' || session.policies?.reseller_login_as !== false)

async function load() {
  ;[list.value, packages.value, features.value] = await Promise.all([get('/accounts'), get('/packages'), get('/packages/features').catch(() => [])])
}
// ?new=1 (from search): open the form at once.
const qroute = useRoute()
onMounted(async () => { await load(); if (qroute.query.new) open() })

const rows = computed(() =>
  list.value.filter((a) => (tab.value === 'all' || a.role === tab.value) && (!q.value || a.username.includes(q.value.toLowerCase()) || a.email.includes(q.value))),
)
const choices = computed(() => packages.value.filter((p) => p.kind === form.value.role && (isAdmin.value ? p.owner_id == null : true)))

function open() {
  form.value = { username: '', email: '', password: '', role: 'user', package_id: null, off: [] }
  show.value = true
}

async function create() {
  busy.value = true
  const f = { ...form.value, package_id: form.value.role === 'admin' ? null : form.value.package_id }
  let r: any
  const okd = await attempt(async () => (r = await post('/accounts', f)))
  busy.value = false
  if (!okd) return
  show.value = false
  created.value = { username: f.username, password: r.password, warning: r.warning }
  if (!r.password && !r.warning) created.value = null
  load()
}

async function loginAs(a: any) {
  if (!(await confirmAction('Log in as', `Open ${a.username}'s panel? You act as this account (it is recorded in Activity) until you go back.`, 'Log in as'))) return
  if (await attempt(() => post(`/accounts/${a.id}/login-as`))) {
    await loadSession()
    router.push('/')
  }
}

const roleBadge = (r: string) => (r === 'admin' ? 'bad' : r === 'reseller' ? 'brand' : '')
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Accounts') }}</h1><p>{{ isAdmin ? $t('Every admin, reseller and user on this server.') : $t('The accounts you manage.') }}</p></div>
  </div>

  <Overview>
    <template #rail>
      <div class="rail-sec">
        <button class="btn primary" @click="open"><Icon name="plus" />{{ $t('New account') }}</button>
        <input v-model="q" class="search" :placeholder="$t('Search accounts')" />
      </div>
      <div class="rail-sec">
        <h3>{{ $t('Accounts') }}</h3>
        <button v-for="t in (isAdmin ? ['all', 'user', 'reseller', 'admin'] : ['all'])" :key="t" class="rail-filter" :class="{ on: tab === t }" @click="tab = t">
          <span>{{ $t(t === 'all' ? 'All' : t[0].toUpperCase() + t.slice(1) + 's') }}</span><span>{{ t === 'all' ? list.length : list.filter((a) => a.role === t).length }}</span>
        </button>
        <div class="rail-row"><span>{{ $t('Suspended') }}</span><span>{{ list.filter((a) => a.status === 'suspended').length }}</span></div>
      </div>
    </template>

  <div class="card flush">
    <div class="table-wrap">
      <table>
        <thead><tr><th>{{ $t('Username') }}</th><th>{{ $t('Role') }}</th><th>{{ $t('Package') }}</th><th v-if="isAdmin">{{ $t('Reseller') }}</th><th>{{ $t('Domains') }}</th><th>{{ $t('Status') }}</th><th>{{ $t('Created') }}</th><th></th></tr></thead>
        <tbody>
          <tr v-for="a in rows" :key="a.id">
            <td><router-link :to="`/accounts/${a.id}`"><b>{{ a.username }}</b></router-link><div class="muted small">{{ a.email }}</div></td>
            <td><span class="badge" :class="roleBadge(a.role)">{{ $t(a.role) }}</span></td>
            <td>{{ a.package || '-' }}</td>
            <td v-if="isAdmin">{{ a.parent || '-' }}</td>
            <td>{{ a.domains }}</td>
            <td><span class="badge" :class="a.status === 'active' ? 'ok' : 'warn'">{{ $t(a.status) }}</span></td>
            <td class="muted small">{{ date(a.created_at) }}</td>
            <td class="actions">
              <button v-if="a.id !== session.user?.id && canLoginAs" class="btn sm" @click="loginAs(a)" :title="$t('Log in as this account')"><Icon name="login" :size="15" />{{ $t('Log in as') }}</button>
            </td>
          </tr>
        </tbody>
      </table>
      <div v-if="!rows.length" class="empty">{{ $t('No accounts yet.') }}</div>
    </div>
  </div>

  </Overview>

  <Modal v-if="show" :title="$t('New account')" @close="show = false">
    <form id="newacc" class="form" @submit.prevent="create">
      <label v-if="isAdmin" class="field"><span>{{ $t('Role') }}</span>
        <select v-model="form.role" @change="form.package_id = null">
          <option value="user">{{ $t('User (hosting account)') }}</option>
          <option value="reseller">{{ $t('Reseller') }}</option>
          <option value="admin">{{ $t('Admin') }}</option>
        </select>
      </label>
      <label class="field"><span>{{ $t('Username') }}</span><input v-model="form.username" required pattern="[a-z][a-z0-9]{2,15}" autocomplete="off" />
        <small>{{ $t('3 to 16 lowercase letters or digits. For users, this is also the Linux account name.') }}</small></label>
      <label class="field"><span>{{ $t('Email') }}</span><input v-model="form.email" type="email" /></label>
      <label class="field"><span>{{ $t('Password') }}</span><input v-model="form.password" type="password" autocomplete="new-password" minlength="10" />
        <small>{{ $t('Leave empty to generate one.') }}</small></label>
      <label v-if="form.role !== 'admin'" class="field"><span>{{ $t('Package') }}</span>
        <select v-model="form.package_id" required>
          <option :value="null" disabled>{{ $t('Pick a package') }}</option>
          <option v-for="p in choices" :key="p.id" :value="p.id">{{ p.name }}</option>
        </select>
        <small v-if="!choices.length">{{ $t('No {0} package yet.', [$t(form.role)]) }} <router-link to="/packages">{{ $t('Create one first.') }}</router-link></small>
      </label>
      <div v-if="form.role === 'user' && form.package_id && features.length" class="field">
        <span>{{ $t('Features') }}</span>
        <FeaturePicker v-model="form.off" :features="features" :locked="locked" />
        <small>{{ $t('Untick what this account should not get. What its package or your own account lacks cannot be given.') }}</small>
      </div>
    </form>
    <template #foot>
      <button class="btn" @click="show = false">{{ $t('Cancel') }}</button>
      <button class="btn primary" form="newacc" :disabled="busy"><span v-if="busy" class="spin" />{{ $t('Create account') }}</button>
    </template>
  </Modal>

  <Modal v-if="created" :title="$t('Account created')" @close="created = null">
    <div class="stack">
      <p style="margin: 0" v-if="created.password">{{ $t('Share these sign-in details with the account owner. The password is shown only once.') }}</p>
      <div v-if="created.password" class="secret">{{ $t('Username: {0}', [created.username]) }}<br />{{ $t('Password: {0}', [created.password]) }}</div>
      <div v-if="created.warning" class="note warn">{{ created.warning }}</div>
    </div>
    <template #foot><button class="btn primary" @click="created = null">{{ $t('Done') }}</button></template>
  </Modal>
</template>
