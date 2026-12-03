<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import FeatureIcon from '../components/FeatureIcon.vue'
import { get, post, del, attempt, toast, waitTask, newer, confirmAction, inUrl } from '../api'
import { learn, t } from '../i18n'

// An addon's mark: its product logo, else a coloured icon for its kind.
const KIND: Record<string, [string, string]> = {
  Web: ['globe', '#1d8cd8'], Mail: ['mail', '#e8751a'], Databases: ['database', '#0f9d9a'], Files: ['folder', '#d69e00'],
  Backups: ['archive', '#1d8cd8'], Security: ['shield', '#d73a49'], Monitoring: ['dashboard', '#1d8cd8'], Containers: ['server', '#6e7781'],
  Server: ['server', '#1f9d55'], Billing: ['package', '#8250df'],
}
const markOf = (a: any) => ({ logo: a.logo, icon: KIND[a.category]?.[0] || 'puzzle', color: KIND[a.category]?.[1] || '#8250df' })

const router = useRouter()
const tab = inUrl<'installed' | 'catalog' | 'catalogs'>('tab', 'installed', ['installed', 'catalog', 'catalogs'])
const installed = ref<any[]>([])
const catalog = ref<any[] | null>(null)
const catalogError = ref('')
const catalogProblems = ref<any[]>([])
const registries = ref<any[]>([])
const newReg = ref({ name: '', url: '', key: '' })
const addingReg = ref(false)
const loadingCatalog = ref(false)
const confirm = ref<any>(null)
const busy = ref('')
const log = ref<{ title: string; text: string } | null>(null)

async function loadInstalled() {
  installed.value = await get('/addons')
  learn(installed.value)
}

async function loadCatalog() {
  loadingCatalog.value = true
  catalogError.value = ''
  try {
    const r = await get('/addons/catalog')
    catalog.value = r.addons || []
    catalogProblems.value = r.errors || []
    learn(catalog.value)
  } catch (e: any) {
    catalogError.value = e.message
  } finally {
    loadingCatalog.value = false
  }
}

async function loadRegistries() {
  registries.value = await get('/addons/registries')
}

onMounted(async () => {
  await loadInstalled()
  loadCatalog()
  loadRegistries()
})

async function addRegistry() {
  addingReg.value = true
  let r: any
  const ok = await attempt(async () => (r = await post('/addons/registries', newReg.value)))
  addingReg.value = false
  if (!ok) return
  toast(t('Source added: {0} addons', [r.addons]))
  newReg.value = { name: '', url: '', key: '' }
  await loadRegistries()
  loadCatalog()
}

async function removeRegistry(r: any) {
  const text = r.installed.length
    ? t('Its addons stay installed ({0}) but get no more updates.', [r.installed.join(', ')])
    : t('Its addons disappear from the catalog.')
  if (!(await confirmAction(t('Remove {0}?', [r.name]), text, 'Remove'))) return
  if (await attempt(() => del(`/addons/registries/${r.id}`), 'Source removed')) {
    await loadRegistries()
    loadCatalog()
  }
}

const byId = computed(() => Object.fromEntries(installed.value.map((a) => [a.id, a])))
const missing = (a: any) => (a.requires || []).filter((r: string) => !byId.value[r])
const nameOf = (id: string) => (catalog.value || []).find((c) => c.id === id)?.name || id
// An installed addon only takes updates from the catalog it came from.
const sameSource = (c: any) => byId.value[c.id] && byId.value[c.id].registry === c.registry
const updates = computed(() => (catalog.value || []).filter((c) => sameSource(c) && newer(c.version, byId.value[c.id].version)))
const updateFor = (a: any) => updates.value.find((c) => c.id === a.id)

async function install(a: any): Promise<boolean> {
  confirm.value = null
  busy.value = a.id
  let r: any
  if (!(await attempt(async () => (r = await post(`/addons/${a.id}/install`, { registry: a.registry }))))) {
    busy.value = ''
    return false
  }
  const job = await waitTask(r.task)
  busy.value = ''
  if (job.status === 'done') {
    toast(t('{0} is installed', [a.name]))
    await loadInstalled()
    return true
  }
  log.value = { title: t('{0} was not installed', [a.name]), text: job.log }
  return false
}

// Updates one at a time; the first that fails stops the queue and shows its log.
async function updateAll() {
  const todo = [...updates.value]
  if (!(await confirmAction('Update all', t('Update {0}? They are installed one after the other.', [todo.map((a) => a.name).join(', ')]), 'Update all', false))) return
  for (const a of todo) if (!(await install(a))) return
}

function size(n: number) {
  return n > 1024 ? (n / 1024).toFixed(0) + ' KB' : n + ' B'
}
// Official addons say so in quiet text; others show their publisher.
const by = (a: any) => a.publisher || (a.official || a.registry === 'official' ? 'litePanel' : '')
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Addons') }}</h1><p>{{ $t('Everything beyond the core is an addon. Install only what this server needs.') }}</p></div>
    <div class="row">
      <button v-if="updates.length > 1" class="btn primary" :disabled="!!busy" @click="updateAll"><Icon name="download" />{{ $t('Update all ({0})', [updates.length]) }}</button>
      <button class="btn" @click="loadInstalled(); loadCatalog()"><Icon name="refresh" />{{ $t('Refresh') }}</button>
    </div>
  </div>

  <div v-thumb class="tabs">
    <button :class="{ on: tab === 'installed' }" @click="tab = 'installed'">{{ $t('Installed ({0})', [installed.length]) }}</button>
    <button :class="{ on: tab === 'catalog' }" @click="tab = 'catalog'">{{ $t('Catalog') }}<span v-if="updates.length"> · {{ $t(updates.length > 1 ? '{0} updates' : '{0} update', [updates.length]) }}</span></button>
    <button :class="{ on: tab === 'catalogs' }" @click="tab = 'catalogs'">{{ $t('Sources') }} ({{ registries.length }})</button>
  </div>

  <template v-if="tab === 'installed'">
    <div v-if="!installed.length" class="card empty">
      {{ $t('No addons yet.') }} <a href="#" @click.prevent="tab = 'catalog'">{{ $t('Browse the catalog') }}</a>.
    </div>
    <div v-else class="grid g2">
      <div v-for="a in installed" :key="a.id" class="card addon pointer" @click="router.push(`/addons/${a.id}`)">
        <div class="spread">
          <div class="row"><FeatureIcon :look="markOf(a)" :size="28" /><div><b>{{ $t(a.name) }}</b><div class="muted small">{{ a.version }}<template v-if="by(a)"> · {{ $t('by {0}', [by(a)]) }}</template><template v-else-if="a.category"> · {{ $t(a.category) }}</template></div></div></div>
          <span class="badge" :class="a.enabled ? 'ok' : ''">{{ a.enabled ? $t('On') : $t('Off') }}</span>
        </div>
        <p class="muted m0 mt-3">{{ $t(a.description) }}</p>
        <div class="row small mt-3">
          <span v-for="s in a.services" :key="s.unit" class="row" style="gap: 6px"><span class="dot" :class="{ ok: s.active === 'active', bad: s.active === 'failed' }" />{{ s.unit }}</span>
          <span v-if="updateFor(a)" class="badge brand">{{ $t('Update available') }}</span>
          <span v-if="a.registry && a.registry !== 'official'" class="badge warn">{{ registries.find((r) => r.id === a.registry)?.name || a.registry }}</span>
          <span v-if="a.source === 'local'" class="badge">{{ $t('Local') }}</span>
        </div>
      </div>
    </div>
  </template>

  <template v-else-if="tab === 'catalog'">
    <div v-for="e in catalogProblems" :key="e.registry" class="note warn mb-3">{{ $t('Could not read {0}: {1}', [e.name, $t(e.error)]) }}</div>
    <div v-if="loadingCatalog" class="card empty"><span class="spin" /> {{ $t('Loading the catalog...') }}</div>
    <div v-else-if="catalogError" class="note bad">{{ catalogError }}</div>
    <div v-else-if="catalog && !catalog.length" class="card empty">{{ $t('The catalog is empty.') }}</div>
    <div v-else class="grid g2">
      <div v-for="a in catalog" :key="a.registry + '/' + a.id" class="card addon">
        <div class="spread">
          <div class="row"><FeatureIcon :look="markOf(a)" :size="28" /><div><b>{{ $t(a.name) }}</b><div class="muted small">{{ a.version }}<template v-if="by(a)"> · {{ $t('by {0}', [by(a)]) }}</template><template v-else-if="a.category"> · {{ $t(a.category) }}</template> · {{ size(a.size) }}</div></div></div>
          <span v-if="byId[a.id] && !sameSource(a)" class="badge">{{ $t('Installed from another source') }}</span>
          <template v-else-if="byId[a.id]">
            <button v-if="newer(a.version, byId[a.id].version)" class="btn sm primary" :disabled="!!busy" @click="confirm = a"><span v-if="busy === a.id" class="spin" />{{ $t('Update to {0}', [a.version]) }}</button>
            <span v-else class="badge ok">{{ $t('Installed') }}</span>
          </template>
          <button v-else-if="a.compatible" class="btn sm primary" :disabled="!!busy" @click="confirm = a"><span v-if="busy === a.id" class="spin" /><Icon v-else name="download" :size="15" />{{ $t('Install') }}</button>
          <span v-else class="badge warn">{{ $t('Not for this system') }}</span>
        </div>
        <p class="muted m0 mt-3">{{ $t(a.description) }}</p>
        <p v-if="!a.official" class="small m0 mt-2"><span class="badge warn">{{ $t('From {0}', [a.registry_name]) }}</span></p>
        <p v-if="a.requires?.length" class="small muted m0 mt-2">{{ $t('Needs {0}', [a.requires.map(nameOf).join(', ')]) }}</p>
      </div>
    </div>
  </template>

  <template v-if="tab === 'catalogs'">
    <div class="card flush mb-4">
      <div class="table-wrap">
        <table>
          <thead><tr><th>{{ $t('Name') }}</th><th>{{ $t('Address') }}</th><th>{{ $t('Signing key') }}</th><th>{{ $t('Installed') }}</th><th></th></tr></thead>
          <tbody>
            <tr v-for="r in registries" :key="r.id">
              <td><b>{{ r.name }}</b> <span v-if="r.official" class="badge ok">{{ $t('Official') }}</span></td>
              <td class="mono small long">{{ r.url }}</td>
              <td class="mono small" :title="r.keys.join(' ')">{{ r.keys[0]?.slice(0, 16) }}…</td>
              <td>{{ r.installed.length }}</td>
              <td class="actions"><button v-if="!r.official" class="btn sm" @click="removeRegistry(r)">{{ $t('Remove') }}</button></td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
    <form class="card form maxw-form" @submit.prevent="addRegistry">
      <b>{{ $t('Add a source') }}</b>
      <div class="note warn small">{{ $t('Addons run as root. Only add sources from publishers you trust: litePanel does not review their addons.') }}</div>
      <label class="field"><span>{{ $t('Name') }}</span><input v-model="newReg.name" required maxlength="60" :placeholder="$t('Example Hosting addons')" /></label>
      <label class="field"><span>{{ $t('Address') }}</span><input v-model="newReg.url" required type="url" pattern="https://.*" placeholder="https://example.com/litepanel-addons" />
        <small>{{ $t('The folder that holds index.json and index.json.sig.') }}</small></label>
      <label class="field"><span>{{ $t('Signing key') }}</span><input v-model="newReg.key" required class="mono" minlength="64" maxlength="64" pattern="[0-9a-fA-F]{64}" spellcheck="false" />
        <small>{{ $t('The publisher\'s public key, 64 hexadecimal characters. The panel checks the signature before adding the source.') }}</small></label>
      <div><button class="btn primary" :disabled="addingReg"><span v-if="addingReg" class="spin" />{{ $t('Add source') }}</button></div>
    </form>
  </template>

  <Modal v-if="confirm" :title="$t(byId[confirm.id] ? 'Update {0}' : 'Install {0}', [$t(confirm.name)])" @close="confirm = null">
    <div class="stack">
      <p class="m0">{{ $t(confirm.description) }}</p>
      <div v-if="confirm.permissions?.length">
        <div class="small" style="font-weight: 600; margin-bottom: 6px">{{ $t('This addon will:') }}</div>
        <ul class="m0 list-pad"><li v-for="p in confirm.permissions" :key="p">{{ $t(p) }}</li></ul>
      </div>
      <div v-if="missing(confirm).length" class="note">{{ $t('{0} will be installed first.', [missing(confirm).map(nameOf).join(', ')]) }}</div>
      <div v-if="confirm.official" class="note small">{{ $t('Addons run with full root access on this server. This one comes from the signed litePanel registry{0}.', [confirm.author ? $t(', by {0}', [confirm.author]) : '']) }}</div>
      <div v-else class="note bad small">{{ $t('This addon comes from {0}, a source you added. litePanel did not review it, and it will run with full root access on this server.', [confirm.registry_name]) }}</div>
    </div>
    <template #foot>
      <button class="btn" @click="confirm = null">{{ $t('Cancel') }}</button>
      <button class="btn primary" @click="install(confirm)">{{ byId[confirm.id] ? $t('Update') : $t('Install') }}</button>
    </template>
  </Modal>
  <Modal v-if="log" :title="log.title" wide @close="log = null"><pre>{{ log.text }}</pre></Modal>
</template>
