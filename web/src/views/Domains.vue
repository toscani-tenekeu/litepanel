<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import { session, get, post, del, attempt, confirmAction, date } from '../api'

const manager = computed(() => session.user?.role !== 'user')
const list = ref<any[]>([])
const users = ref<any[]>([])
const q = ref('')
const show = ref(false)
const form = ref({ kind: 'domain', name: '', parent_id: null as number | null, user_id: null as number | null })

async function load() {
  list.value = await get('/domains')
  if (manager.value) users.value = (await get('/accounts?role=user')).filter((u: any) => u.status === 'active')
}
onMounted(load)

const rows = computed(() => list.value.filter((d) => !q.value || d.name.includes(q.value.toLowerCase()) || d.owner.includes(q.value.toLowerCase())))
const owner = computed(() => (manager.value ? form.value.user_id : session.user?.id))
const parents = computed(() => list.value.filter((d) => d.kind === 'domain' && d.user_id === owner.value))

function open() {
  form.value = { kind: 'domain', name: '', parent_id: null, user_id: users.value[0]?.id ?? null }
  show.value = true
}

async function create() {
  const f = form.value
  const body: any = { kind: f.kind, name: f.name }
  if (f.kind !== 'domain') body.parent_id = f.parent_id
  if (manager.value) body.user_id = f.user_id
  if (await attempt(() => post('/domains', body), 'Domain added')) {
    show.value = false
    load()
  }
}

async function remove(d: any) {
  const extra = d.kind === 'domain' ? ' Its subdomains and aliases are removed too.' : ''
  if (!(await confirmAction('Remove domain', `Remove ${d.name}?${extra}`, 'Remove'))) return
  if (await attempt(() => del(`/domains/${d.id}`), 'Domain removed')) load()
}
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Domains') }}</h1><p>{{ $t('Domains, subdomains and aliases. Install a web server addon to serve sites on them.') }}</p></div>
    <button class="btn primary" @click="open"><Icon name="plus" />{{ $t('Add domain') }}</button>
  </div>

  <div class="card flush">
    <div class="card-head">
      <input v-model="q" class="search" :placeholder="$t('Search domains')" />
      <span class="muted small">{{ $t('{0} records', [rows.length]) }}</span>
    </div>
    <div class="table-wrap">
      <table>
        <thead><tr><th>{{ $t('Name') }}</th><th>{{ $t('Type') }}</th><th>{{ $t('Points to') }}</th><th v-if="manager">{{ $t('Account') }}</th><th>{{ $t('Added') }}</th><th></th></tr></thead>
        <tbody>
          <tr v-for="d in rows" :key="d.id">
            <td><router-link :to="`/domains/${d.name}`"><b :style="{ paddingLeft: d.kind === 'domain' ? 0 : '14px' }">{{ d.name }}</b></router-link></td>
            <td><span class="badge" :class="d.kind === 'domain' ? 'brand' : ''">{{ $t(d.kind) }}</span></td>
            <td class="muted">{{ d.parent || '-' }}</td>
            <td v-if="manager">{{ d.owner }}</td>
            <td class="muted small">{{ date(d.created_at) }}</td>
            <td class="actions"><button class="btn sm icon ghost danger" :title="$t('Remove')" @click="remove(d)"><Icon name="trash" :size="16" /></button></td>
          </tr>
        </tbody>
      </table>
      <div v-if="!rows.length" class="empty">{{ $t('No domains yet.') }}</div>
    </div>
  </div>

  <Modal v-if="show" :title="$t('Add domain')" @close="show = false">
    <form id="dom" class="form" @submit.prevent="create">
      <label v-if="manager" class="field"><span>{{ $t('Account') }}</span>
        <select v-model="form.user_id" required @change="form.parent_id = null">
          <option v-for="u in users" :key="u.id" :value="u.id">{{ u.username }}</option>
        </select>
        <small v-if="!users.length">{{ $t('Create a user account first.') }}</small>
      </label>
      <label class="field"><span>{{ $t('Type') }}</span>
        <select v-model="form.kind">
          <option value="domain">{{ $t('Domain') }}</option>
          <option value="subdomain">{{ $t('Subdomain') }}</option>
          <option value="alias">{{ $t('Alias (another name for a domain)') }}</option>
        </select>
      </label>
      <label v-if="form.kind !== 'domain'" class="field"><span>{{ form.kind === 'alias' ? $t('Alias of') : $t('Parent domain') }}</span>
        <select v-model="form.parent_id" required>
          <option v-for="p in parents" :key="p.id" :value="p.id">{{ p.name }}</option>
        </select>
        <small v-if="!parents.length">{{ $t('Add a domain first.') }}</small>
      </label>
      <label class="field"><span>{{ form.kind === 'subdomain' ? $t('Subdomain') : $t('Domain name') }}</span>
        <input v-model="form.name" required :placeholder="form.kind === 'subdomain' ? 'blog' : 'example.com'" autocomplete="off" />
        <small v-if="form.kind === 'subdomain' && form.parent_id">Becomes {{ form.name || 'blog' }}.{{ parents.find((p) => p.id === form.parent_id)?.name }}</small>
      </label>
    </form>
    <template #foot>
      <button class="btn" @click="show = false">{{ $t('Cancel') }}</button>
      <button class="btn primary" form="dom">{{ $t('Add') }}</button>
    </template>
  </Modal>
</template>
