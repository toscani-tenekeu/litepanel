<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import FeaturePicker from '../components/FeaturePicker.vue'
import { session, get, post, put, del, attempt, confirmAction, toast, mb, limit } from '../api'
import { lang } from '../i18n'

const isAdmin = computed(() => session.user?.role === 'admin')
const list = ref<any[]>([])
const edit = ref<any>(null)
const busy = ref(false)

const blank = () => ({ id: 0, name: '', kind: 'user', disk_mb: 1024, bandwidth_mb: 10240, domains: 1, subdomains: 5, aliases: 5, inodes: 0, cpu_pct: 100, ram_mb: 1024, max_users: 0, off: ['vps', 'docker'], owner_id: null as number | null })
const fields = [
  ['disk_mb', 'Disk (MB)'], ['bandwidth_mb', 'Bandwidth per month (MB)'], ['domains', 'Domains'], ['subdomains', 'Subdomains'],
  ['aliases', 'Domain aliases'], ['inodes', 'Files (inodes)'], ['cpu_pct', 'CPU (% of one core)'], ['ram_mb', 'Memory (MB)'],
] as const

const features = ref<any[]>([])
async function load() {
  list.value = await get('/packages')
  features.value = await get('/packages/features').catch(() => [])
  if (isAdmin.value) resellers.value = (await get('/accounts').catch(() => [])).filter((a: any) => a.role === 'reseller')
}
// Features a reseller's own package leaves out stay out of the packages it sells.
const ownOff = computed<string[]>(() => (session.user?.role === 'reseller' ? session.features_off || [] : []))
// The admin can make packages for a reseller; a reseller may be barred from making its own.
const resellers = ref<any[]>([])
const canEdit = computed(() => session.user?.role !== 'reseller' || session.policies?.reseller_packages !== false)
function openEdit(p: any) {
  edit.value = { ...p, off: [...(p.off || [])] }
}
onMounted(load)

async function save() {
  busy.value = true
  const p = { ...edit.value }
  let r: any
  const okd = await attempt(async () => (r = p.id ? await put(`/packages/${p.id}`, p) : await post('/packages', p)), p.id ? 'Package saved' : 'Package created')
  busy.value = false
  if (!okd) return
  for (const w of r.warnings || []) toast(w, 'error')
  edit.value = null
  load()
}

async function remove(p: any) {
  if (!(await confirmAction('Delete package', `Delete the package ${p.name}?`, 'Delete'))) return
  if (await attempt(() => del(`/packages/${p.id}`), 'Package deleted')) load()
}
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Packages') }}</h1><p>{{ canEdit ? $t('Limits you give to accounts. 0 means unlimited.') : $t('The server admin makes your packages. You choose one for each new account.') }}</p></div>
    <button v-if="canEdit" class="btn primary" @click="edit = blank()"><Icon name="plus" />{{ $t('New package') }}</button>
  </div>

  <div class="card flush">
    <div class="table-wrap">
      <table>
        <thead><tr><th>{{ $t('Name') }}</th><th>{{ $t('Type') }}</th><th>{{ $t('Disk') }}</th><th>{{ $t('Bandwidth') }}</th><th>{{ $t('Domains') }}</th><th>{{ $t('CPU') }}</th><th>{{ $t('Memory') }}</th><th>{{ $t('Accounts') }}</th><th v-if="isAdmin">{{ $t('Owner') }}</th><th></th></tr></thead>
        <tbody>
          <tr v-for="p in list" :key="p.id">
            <td><b>{{ p.name }}</b></td>
            <td><span class="badge" :class="p.kind === 'reseller' ? 'brand' : ''">{{ $t(p.kind) }}</span></td>
            <td>{{ mb(p.disk_mb) }}</td>
            <td>{{ mb(p.bandwidth_mb) }}</td>
            <td>{{ limit(p.domains) }}</td>
            <td>{{ p.cpu_pct ? p.cpu_pct + '%' : $t('Unlimited') }}</td>
            <td>{{ mb(p.ram_mb) }}</td>
            <td>{{ p.users }}<span v-if="p.kind === 'reseller'" class="muted small"> {{ $t('· up to {0} each', [limit(p.max_users)]) }}</span></td>
            <td v-if="isAdmin">{{ p.owner || $t('admin') }}</td>
            <td class="actions">
              <template v-if="canEdit">
              <button class="btn sm icon ghost" :title="$t('Edit')" @click="openEdit(p)"><Icon name="edit" :size="16" /></button>
              <button class="btn sm icon ghost danger" :title="$t('Delete')" @click="remove(p)"><Icon name="trash" :size="16" /></button>
              </template>
            </td>
          </tr>
        </tbody>
      </table>
      <div v-if="!list.length" class="empty">{{ $t('No packages yet. Create one before adding accounts.') }}</div>
    </div>
  </div>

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
      </div>
      <div v-if="features.length" class="field">
        <span>{{ $t('Features') }}</span>
        <FeaturePicker v-model="edit.off" :features="features" :locked="ownOff" />
        <small>{{ $t('Accounts on this package see only what is ticked. VPS and Docker use real server resources, so give them only to packages meant for it.') }}</small>
      </div>
    </form>
    <template #foot>
      <button class="btn" @click="edit = null">{{ $t('Cancel') }}</button>
      <button class="btn primary" form="pkg" :disabled="busy">{{ $t('Save') }}</button>
    </template>
  </Modal>
</template>
