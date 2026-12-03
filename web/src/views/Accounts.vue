<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import Overview from '../components/layout/Overview.vue'
import FeaturePicker from '../components/FeaturePicker.vue'
import Meter from '../components/Meter.vue'
import { session, get, post, patch, del, attempt, loadSession, inUrl, copy, date, ago, confirmAction, limit, mb, toast } from '../api'
import { locale, t } from '../i18n'

const router = useRouter()
const isAdmin = computed(() => session.user?.role === 'admin')
const list = ref<any[]>([])
const packages = ref<any[]>([])
const tab = inUrl('tab', 'all', ['all', 'user', 'reseller', 'admin', 'suspended'])
const q = ref('')
const show = ref(false)
const created = ref<{ username: string; password: string; warning?: string; role: string } | null>(null)
const busy = ref(false)
const panelUrl = location.origin
const createdId = computed(() => list.value.find((a) => a.username === created.value?.username)?.id)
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
const closeMenu = (e: Event) => { if (!(e.target as HTMLElement).closest('.menu-wrap')) menu.value = null }
onMounted(async () => { document.addEventListener('click', closeMenu); await load(); if (qroute.query.new) open() })
onBeforeUnmount(() => document.removeEventListener('click', closeMenu))

const sort = ref<'username' | 'created_at' | 'domains' | 'disk'>('username')
const asc = ref(true)
function sortBy(k: typeof sort.value) {
  if (sort.value === k) asc.value = !asc.value
  else { sort.value = k; asc.value = k === 'username' }
}
const rows = computed(() => {
  const n = q.value.toLowerCase()
  const f = list.value.filter((a) => (tab.value === 'all' || (tab.value === 'suspended' ? a.status === 'suspended' : a.role === tab.value)) && (!n || a.username.includes(n) || (a.email || '').toLowerCase().includes(n)))
  const d = asc.value ? 1 : -1
  return f.sort((x, y) => d * (sort.value === 'username' ? x.username.localeCompare(y.username) : sort.value === 'disk' ? (x.usage?.disk_mb || 0) - (y.usage?.disk_mb || 0) : (x[sort.value] || 0) - (y[sort.value] || 0)))
})
// Disk used against the account's package, from the values the panel caches (about 5 minutes old).
const used = (n: number) => (n ? mb(n) : '0 MB')
const diskLimit = (a: any) => packages.value.find((p) => p.id === a.package_id)?.disk_mb || 0
const diskPct = (a: any) => (diskLimit(a) && a.usage?.disk_mb != null ? (a.usage.disk_mb / diskLimit(a)) * 100 : 0)
// A reseller's own package, and what it has given out to its accounts.
const own = computed(() => session.package)
const given = (f: string) => list.value.reduce((n, a) => n + (packages.value.find((p) => p.id === a.package_id)?.[f] || 0), 0)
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
  created.value = { username: f.username, password: r.password, warning: r.warning, role: f.role }
  if (!r.password && !r.warning) {
    created.value = null
    toast('Account created')
  }
  load()
}

async function loginNew() {
  const a = list.value.find((x) => x.username === created.value?.username)
  created.value = null
  if (a) loginAs(a)
}

async function loginAs(a: any) {
  if (!(await confirmAction('Log in as', t("Open {0}'s panel? You act as this account (it is recorded in Activity) until you go back.", [a.username]), 'Log in as', false))) return
  if (await attempt(() => post(`/accounts/${a.id}/login-as`))) {
    await loadSession()
    router.push('/')
  }
}

const initials = (n: string) => n.slice(0, 2).toUpperCase()
const when = (ts: number) => (Date.now() / 1000 - ts < 30 * 86400 ? ago(ts) : new Date(ts * 1000).toLocaleDateString(locale(), { dateStyle: 'medium' }))

// Row menu and the two small forms it opens.
const menu = ref<number | null>(null)
const sub = ref<{ kind: 'package' | 'password'; a: any } | null>(null)
const newPkg = ref<number | null>(null)
const newPass = ref('')
const subBusy = ref(false)
const pkgChoices = computed(() => packages.value.filter((p) => sub.value && p.kind === sub.value.a.role && (isAdmin.value ? p.owner_id == null : true)))
function openSub(kind: 'package' | 'password', a: any) {
  menu.value = null
  newPkg.value = a.package_id
  newPass.value = ''
  sub.value = { kind, a }
}
async function saveSub() {
  const a = sub.value!.a
  const body = sub.value!.kind === 'package' ? { package_id: newPkg.value } : { password: newPass.value }
  let r: any
  subBusy.value = true
  const okd = await attempt(async () => (r = await patch(`/accounts/${a.id}`, body)), 'Saved')
  subBusy.value = false
  if (okd) {
    if (r?.warning) toast(r.warning, 'error')
    sub.value = null
    load()
  }
}
async function toggle(a: any) {
  menu.value = null
  const s = a.status === 'active'
  if (s && !(await confirmAction('Suspend account', t('Suspend {0}? They cannot sign in and their processes stop.', [a.username]) + (a.role === 'reseller' ? ' ' + t('All accounts of this reseller are suspended too.') : ''), 'Suspend'))) return
  if (await attempt(() => post(`/accounts/${a.id}/${s ? 'suspend' : 'unsuspend'}`), s ? 'Account suspended' : 'Account active again')) load()
}
async function remove(a: any) {
  menu.value = null
  if (!(await confirmAction('Delete account', t('Delete {0} and all its files and domains? This cannot be undone.', [a.username]), 'Delete'))) return
  if (await attempt(() => del(`/accounts/${a.id}`), 'Account deleted')) load()
}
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
        <button class="rail-filter" :class="{ on: tab === 'suspended' }" @click="tab = 'suspended'"><span>{{ $t('Suspended') }}</span><span>{{ list.filter((a) => a.status === 'suspended').length }}</span></button>
      </div>
      <div v-if="!isAdmin && own" class="rail-sec">
        <h3>{{ $t('Your allocation') }}</h3>
        <div class="rail-meter"><div class="spread"><span>{{ $t('Accounts') }}</span><span>{{ $t('{0} of {1}', [list.length, limit(own.max_users)]) }}</span></div><Meter :used="list.length" :total="own.max_users || 0" /></div>
        <div class="rail-meter"><div class="spread"><span>{{ $t('Disk') }}</span><span>{{ mb(given('disk_mb')) }} / {{ mb(own.disk_mb) }}</span></div><Meter :used="given('disk_mb')" :total="own.disk_mb || 0" /></div>
        <div class="rail-meter"><div class="spread"><span>{{ $t('Bandwidth') }}</span><span>{{ mb(given('bandwidth_mb')) }} / {{ mb(own.bandwidth_mb) }}</span></div><Meter :used="given('bandwidth_mb')" :total="own.bandwidth_mb || 0" /></div>
        <div class="rail-meter"><div class="spread"><span>{{ $t('Domains') }}</span><span>{{ given('domains') }} / {{ limit(own.domains) }}</span></div><Meter :used="given('domains')" :total="own.domains || 0" /></div>
        <small class="muted">{{ $t('Given out by the packages of your accounts.') }}</small>
      </div>
    </template>

  <div class="card flush">
    <div class="acc" :class="{ rs: !isAdmin }" v-if="rows.length">
      <div class="acc-row acc-head">
        <button class="acc-sort" :class="{ on: sort === 'username' }" @click="sortBy('username')">{{ $t('Account') }}<Icon v-if="sort === 'username'" name="chevron" :size="14" class="sort-ico" :class="{ up: asc }" /></button>
        <span v-if="isAdmin">{{ $t('Role') }}</span>
        <span>{{ $t('Package') }}</span>
        <button class="acc-sort" :class="{ on: sort === 'disk' }" @click="sortBy('disk')">{{ $t('Disk') }}<Icon v-if="sort === 'disk'" name="chevron" :size="14" class="sort-ico" :class="{ up: asc }" /></button>
        <button class="acc-sort" :class="{ on: sort === 'domains' }" @click="sortBy('domains')">{{ $t('Domains') }}<Icon v-if="sort === 'domains'" name="chevron" :size="14" class="sort-ico" :class="{ up: asc }" /></button>
        <span>{{ $t('Status') }}</span>
        <button class="acc-sort" :class="{ on: sort === 'created_at' }" @click="sortBy('created_at')">{{ $t('Created') }}<Icon v-if="sort === 'created_at'" name="chevron" :size="14" class="sort-ico" :class="{ up: asc }" /></button>
        <span></span>
      </div>
      <div v-for="a in rows" :key="a.id" class="acc-row pointer" @click="router.push(`/accounts/${a.id}`)">
        <div class="acc-who">
          <span class="acc-av">{{ initials(a.username) }}</span>
          <div class="acc-name"><span class="row"><router-link :to="`/accounts/${a.id}`" @click.stop><b>{{ a.username }}</b></router-link><span v-if="a.personal_of_name" class="badge" :title="$t('Personal account of {0}', [a.personal_of_name])">{{ $t('Personal') }}</span></span><div class="muted small">{{ a.email || '-' }}</div></div>
        </div>
        <span v-if="isAdmin" class="acc-role">{{ $t(a.role) }}</span>
        <div class="acc-pkg" :data-l="$t('Package')"><span>{{ a.package || '-' }}</span><div v-if="isAdmin && a.parent" class="muted small">{{ $t('via {0}', [a.parent]) }}</div></div>
        <div class="acc-disk" :data-l="$t('Disk')">
          <template v-if="a.usage && a.usage.disk_mb != null">
            <Meter :used="a.usage.disk_mb" :total="diskLimit(a)" />
            <div class="small" :class="{ 'acc-over': diskPct(a) >= 100 }">{{ used(a.usage.disk_mb) }} / {{ diskLimit(a) ? mb(diskLimit(a)) : $t('Unlimited') }}</div>
          </template>
          <span v-else class="muted">-</span>
        </div>
        <div class="acc-dom" :data-l="$t('Domains')"><span>{{ a.domains }}</span><div v-if="a.role === 'reseller'" class="muted small">{{ $t('{0} accounts', [a.users || 0]) }}</div></div>
        <span class="badge" :class="a.status === 'active' ? 'ok' : 'warn'">{{ $t(a.status) }}</span>
        <span class="muted small acc-date" :data-l="$t('Created')" :title="date(a.created_at)">{{ when(a.created_at) }}</span>
        <div class="acc-act" @click.stop>
          <template v-if="a.id !== session.user?.id">
            <button v-if="canLoginAs" class="btn sm" @click="loginAs(a)" :title="$t('Log in as this account')"><Icon name="login" :size="15" />{{ $t('Log in as') }}</button>
            <div class="menu-wrap">
              <button class="btn ghost icon sm" :aria-label="$t('More actions')" :aria-expanded="menu === a.id" @click="menu = menu === a.id ? null : a.id"><Icon name="more" :size="16" /></button>
              <div v-if="menu === a.id" class="menu">
                <button @click="toggle(a)"><Icon name="power" :size="16" />{{ a.status === 'active' ? $t('Suspend') : $t('Unsuspend') }}</button>
                <button v-if="a.role !== 'admin'" @click="openSub('package', a)"><Icon name="package" :size="16" />{{ $t('Change package') }}</button>
                <button @click="openSub('password', a)"><Icon name="key" :size="16" />{{ $t('Reset password') }}</button>
                <button @click="remove(a)"><Icon name="trash" :size="16" />{{ $t('Delete') }}</button>
              </div>
            </div>
          </template>
        </div>
      </div>
    </div>
    <div v-else class="empty">{{ list.length ? $t('No account matches your search.') : $t('No accounts yet.') }}</div>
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

  <Modal v-if="sub" :title="sub.kind === 'package' ? $t('Change package') : $t('Reset password')" @close="sub = null">
    <form id="subf" class="form" @submit.prevent="saveSub">
      <p class="m0 muted">{{ sub.a.username }}</p>
      <label v-if="sub.kind === 'package'" class="field"><span>{{ $t('Package') }}</span>
        <select v-model="newPkg"><option v-for="p in pkgChoices" :key="p.id" :value="p.id">{{ p.name }}</option></select></label>
      <label v-else class="field"><span>{{ $t('New password') }}</span><input v-model="newPass" type="password" autocomplete="new-password" minlength="10" required />
        <small>{{ $t('Setting a password signs the account out everywhere.') }}</small></label>
    </form>
    <template #foot>
      <button class="btn" @click="sub = null">{{ $t('Cancel') }}</button>
      <button class="btn primary" form="subf" :disabled="subBusy"><span v-if="subBusy" class="spin" />{{ $t('Save') }}</button>
    </template>
  </Modal>

  <Modal v-if="created" :title="$t('Account created')" @close="created = null">
    <div class="stack">
      <p class="m0" v-if="created.password">{{ $t('Share these sign-in details with the account owner. The password is shown only once.') }}</p>
      <div v-if="created.password" class="secret">{{ $t('Panel: {0}', [panelUrl]) }}<br />{{ $t('Username: {0}', [created.username]) }}<br />{{ $t('Password: {0}', [created.password]) }}</div>
      <div v-if="created.password" class="row">
        <button class="btn sm" @click="copy(panelUrl)"><Icon name="copy" :size="14" />{{ $t('Copy address') }}</button>
        <button class="btn sm" @click="copy(created.username)"><Icon name="copy" :size="14" />{{ $t('Copy username') }}</button>
        <button class="btn sm" @click="copy(created.password)"><Icon name="copy" :size="14" />{{ $t('Copy password') }}</button>
      </div>
      <div v-if="created.warning" class="note warn">{{ created.warning }}</div>
    </div>
    <template #foot>
      <button v-if="created.role === 'user'" class="btn" @click="router.push(`/domains?new=1&user=${createdId}`)">{{ $t('Add its first domain') }}</button>
      <button v-if="createdId && canLoginAs" class="btn" @click="loginNew"><Icon name="login" :size="15" />{{ $t('Log in as') }}</button>
      <button class="btn primary" @click="created = null">{{ $t('Done') }}</button>
    </template>
  </Modal>
</template>
