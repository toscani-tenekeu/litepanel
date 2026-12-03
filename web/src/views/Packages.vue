<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import Overview from '../components/layout/Overview.vue'
import BrandIcon from '../components/BrandIcon.vue'
import { logoFor } from '../logos'
import FeaturePicker from '../components/FeaturePicker.vue'
import { session, get, post, put, del, attempt, confirmAction, inUrl, toast, mb, limit } from '../api'
import { lang, learn, t } from '../i18n'

const isAdmin = computed(() => session.user?.role === 'admin')
const list = ref<any[]>([])
const edit = ref<any>(null)
const busy = ref(false)

const blank = () => ({ id: 0, name: '', kind: 'user', disk_mb: 1024, bandwidth_mb: 10240, domains: 1, subdomains: 5, aliases: 5, inodes: 0, cpu_pct: 100, ram_mb: 1024, max_users: 0, off: ['vps', 'docker'], limits: {} as Record<string, number>, owner_id: null as number | null })
const fields = [
  ['disk_mb', 'Disk (MB)'], ['bandwidth_mb', 'Bandwidth per month (MB)'], ['domains', 'Domains'], ['subdomains', 'Subdomains'],
  ['aliases', 'Domain aliases'], ['inodes', 'Files (inodes)'], ['cpu_pct', 'CPU (% of one core)'], ['ram_mb', 'Memory (MB)'],
] as const

const features = ref<any[]>([])
// Limits enabled addons declare (VPS count...), stored per package in `limits`.
const addonLimits = ref<any[]>([])
const kind = inUrl('kind', 'all', ['all', 'user', 'reseller'])
const expanded = ref<number[]>([])
const toggleFeatures = (id: number) => (expanded.value = expanded.value.includes(id) ? expanded.value.filter((x) => x !== id) : [...expanded.value, id])
const shown = computed(() => list.value.filter((p) => kind.value === 'all' || p.kind === kind.value))
const allowed = (p: any) => features.value.filter((f) => !(p.off || []).includes(f.id))
async function load() {
  list.value = await get('/packages')
  features.value = await get('/packages/features').catch(() => [])
  addonLimits.value = await get('/packages/limits').catch(() => [])
  learn(addonLimits.value)
  if (isAdmin.value) resellers.value = (await get('/accounts').catch(() => [])).filter((a: any) => a.role === 'reseller')
}
// Features a reseller's own package leaves out stay out of the packages it sells.
const ownOff = computed<string[]>(() => (session.user?.role === 'reseller' ? session.features_off || [] : []))
// The admin can make packages for a reseller; a reseller may be barred from making its own.
const resellers = ref<any[]>([])
const canEdit = computed(() => session.user?.role !== 'reseller' || session.policies?.reseller_packages !== false)
function openEdit(p: any) {
  edit.value = { ...p, off: [...(p.off || [])], limits: { ...(p.limits || {}) } }
}
onMounted(load)

async function save() {
  busy.value = true
  const p = { ...edit.value }
  // An empty box means unlimited (0).
  p.limits = Object.fromEntries(Object.entries(p.limits || {}).map(([k, v]) => [k, Number(v) || 0]))
  let r: any
  const okd = await attempt(async () => (r = p.id ? await put(`/packages/${p.id}`, p) : await post('/packages', p)), p.id ? 'Package saved' : 'Package created')
  busy.value = false
  if (!okd) return
  for (const w of r.warnings || []) toast(w, 'error')
  edit.value = null
  load()
}

async function remove(p: any) {
  if (!(await confirmAction('Delete package', t('Delete the package {0}?', [p.name]), 'Delete'))) return
  if (await attempt(() => del(`/packages/${p.id}`), 'Package deleted')) load()
}
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Packages') }}</h1><p>{{ canEdit ? $t('Limits you give to accounts. 0 means unlimited.') : $t('The server admin makes your packages. You choose one for each new account.') }}</p></div>
  </div>

  <Overview>
    <template #rail>
      <div v-if="canEdit" class="rail-sec">
        <button class="btn primary" @click="edit = blank()"><Icon name="plus" />{{ $t('New package') }}</button>
      </div>
      <div class="rail-sec">
        <h3>{{ $t('Packages') }}</h3>
        <button v-for="k in (isAdmin ? ['all', 'user', 'reseller'] : ['all'])" :key="k" class="rail-filter" :class="{ on: kind === k }" @click="kind = k">
          <span>{{ $t(k === 'all' ? 'All' : k === 'user' ? 'User packages' : 'Reseller packages') }}</span><span>{{ k === 'all' ? list.length : list.filter((p) => p.kind === k).length }}</span>
        </button>
        <div class="rail-row"><span>{{ $t('Accounts on them') }}</span><span>{{ list.reduce((n, p) => n + (p.users || 0), 0) }}</span></div>
      </div>
    </template>

    <div class="dom-grid">
      <div v-for="p in shown" :key="p.id" class="dom-card pkg-card">
        <div class="spread ai-start">
          <div><div class="dom-name">{{ p.name }}</div>
            <div class="muted small">{{ $t(p.kind === 'reseller' ? 'Reseller package' : 'User package') }}<template v-if="isAdmin"> · {{ p.owner || $t('admin') }}</template> · {{ $t('{0} accounts', [p.users]) }}</div></div>
          <div v-if="canEdit" class="row" style="gap: 2px; flex-wrap: nowrap">
            <button class="btn sm icon ghost" :title="$t('Edit')" @click="openEdit(p)"><Icon name="edit" :size="15" /></button>
            <button class="btn sm icon ghost danger" :title="$t('Delete')" @click="remove(p)"><Icon name="trash" :size="15" /></button>
          </div>
        </div>
        <div class="pkg-limits">
          <div><span>{{ $t('Disk') }}</span><b>{{ mb(p.disk_mb) }}</b></div>
          <div><span>{{ $t('Bandwidth') }}</span><b>{{ mb(p.bandwidth_mb) }}</b></div>
          <div><span>{{ $t('Domains') }}</span><b>{{ limit(p.domains) }}</b></div>
          <div><span>{{ $t('CPU') }}</span><b>{{ p.cpu_pct ? p.cpu_pct + '%' : $t('Unlimited') }}</b></div>
          <div><span>{{ $t('Memory') }}</span><b>{{ mb(p.ram_mb) }}</b></div>
          <div v-if="p.kind === 'reseller'"><span>{{ $t('Max accounts') }}</span><b>{{ limit(p.max_users) }}</b></div>
          <div v-for="l in addonLimits" :key="l.id"><span>{{ $t(l.label) }}</span><b>{{ limit(p.limits?.[l.id] || 0) }}</b></div>
        </div>
        <div v-if="features.length" class="pkg-features">
          <button class="pkg-sum" :aria-expanded="expanded.includes(p.id)" @click="toggleFeatures(p.id)">
            <Icon name="chevron" :size="13" class="sort-ico" :class="{ up: expanded.includes(p.id) }" />{{ $t('{0} features', [allowed(p).length]) }} · {{ $t('{0} off', [features.length - allowed(p).length]) }}
          </button>
          <template v-if="expanded.includes(p.id)">
            <span v-for="f in allowed(p)" :key="f.id" class="pkg-feature" :title="f.name"><BrandIcon v-if="logoFor(f.id)" :name="f.id" :size="13" />{{ $t(f.name) }}</span>
            <span v-if="!allowed(p).length" class="muted small">{{ $t('No features') }}</span>
          </template>
        </div>
      </div>
    </div>
    <div v-if="!shown.length" class="empty">{{ $t('No packages yet. Create one before adding accounts.') }}</div>
  </Overview>

  <Modal v-if="edit" :title="$t(edit.id ? 'Edit package' : 'New package')" @close="edit = null">
    <form id="pkg" class="form" @submit.prevent="save">
      <label class="field"><span>{{ $t('Name') }}</span><input v-model="edit.name" required maxlength="60" /></label>
      <label v-if="isAdmin && !edit.id" class="field"><span>{{ $t('Type') }}</span>
        <select v-model="edit.kind"><option value="user">{{ $t('User package') }}</option><option value="reseller">{{ $t('Reseller package') }}</option></select>
        <small v-if="edit.kind === 'reseller'">{{ $t('For resellers, disk, bandwidth and domains are totals they can share among their accounts.') }}</small>
      </label>
      <label v-if="isAdmin && !edit.id && edit.kind === 'user' && resellers.length" class="field"><span>{{ $t('For') }}</span>
        <select v-model="edit.owner_id">
          <option :value="null">{{ $t('My own accounts') }}</option>
          <option v-for="r in resellers" :key="r.id" :value="r.id">{{ $t('Reseller {0}', [r.username]) }}</option>
        </select>
        <small>{{ $t('A package made for a reseller shows in its list, so it can use it for its accounts.') }}</small>
      </label>
      <div class="form cols">
        <label v-for="[k, label] in fields" :key="k" class="field"><span>{{ $t(label) }}</span><input v-model.number="edit[k]" type="number" min="0" /></label>
        <label v-if="edit.kind === 'reseller'" class="field"><span>{{ $t('Max accounts') }}</span><input v-model.number="edit.max_users" type="number" min="0" /></label>
        <label v-for="l in addonLimits" :key="l.id" class="field"><span>{{ $t(l.label) }}</span><input v-model.number="edit.limits[l.id]" type="number" min="0" placeholder="0" />
          <small v-if="l.help">{{ $t(l.help) }}</small></label>
      </div>
      <div v-if="features.length" class="field">
        <span>{{ $t('Features') }}</span>
        <FeaturePicker v-model="edit.off" :features="features" :locked="ownOff" />
        <small>{{ $t('Accounts on this package see only what is ticked. VPS and Docker use real server resources, so give them only to packages meant for it.') }}</small>
      </div>
    </form>
    <template #foot>
      <button class="btn" @click="edit = null">{{ $t('Cancel') }}</button>
      <button class="btn primary" form="pkg" :disabled="busy"><span v-if="busy" class="spin" />{{ $t('Save') }}</button>
    </template>
  </Modal>
</template>
