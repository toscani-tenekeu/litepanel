<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import { get, post, attempt, toast, waitTask, newer } from '../api'
import { learn } from '../i18n'

const router = useRouter()
const tab = ref<'installed' | 'catalog'>('installed')
const installed = ref<any[]>([])
const catalog = ref<any[] | null>(null)
const catalogError = ref('')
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
    catalog.value = (await get('/addons/catalog')).addons || []
    learn(catalog.value)
  } catch (e: any) {
    catalogError.value = e.message
  } finally {
    loadingCatalog.value = false
  }
}

onMounted(async () => {
  await loadInstalled()
  loadCatalog()
})

const byId = computed(() => Object.fromEntries(installed.value.map((a) => [a.id, a])))
const missing = (a: any) => (a.requires || []).filter((r: string) => !byId.value[r])
const nameOf = (id: string) => (catalog.value || []).find((c) => c.id === id)?.name || id
const updates = computed(() => (catalog.value || []).filter((c) => byId.value[c.id] && newer(c.version, byId.value[c.id].version)))

async function install(a: any) {
  confirm.value = null
  busy.value = a.id
  let r: any
  if (!(await attempt(async () => (r = await post(`/addons/${a.id}/install`))))) {
    busy.value = ''
    return
  }
  const t = await waitTask(r.task)
  busy.value = ''
  if (t.status === 'done') {
    toast(`${a.name} is installed`)
    await loadInstalled()
  } else {
    log.value = { title: `${a.name} was not installed`, text: t.log }
  }
}

function size(n: number) {
  return n > 1024 ? (n / 1024).toFixed(0) + ' KB' : n + ' B'
}
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Addons') }}</h1><p>{{ $t('Everything beyond the core is an addon. Install only what this server needs.') }}</p></div>
    <button class="btn" @click="loadInstalled(); loadCatalog()"><Icon name="refresh" />{{ $t('Refresh') }}</button>
  </div>

  <div class="tabs">
    <button :class="{ on: tab === 'installed' }" @click="tab = 'installed'">{{ $t('Installed ({0})', [installed.length]) }}</button>
    <button :class="{ on: tab === 'catalog' }" @click="tab = 'catalog'">{{ $t('Catalog') }}<span v-if="updates.length"> · {{ $t(updates.length > 1 ? '{0} updates' : '{0} update', [updates.length]) }}</span></button>
  </div>

  <template v-if="tab === 'installed'">
    <div v-if="!installed.length" class="card empty">
      {{ $t('No addons yet.') }} <a href="#" @click.prevent="tab = 'catalog'">{{ $t('Browse the catalog') }}</a>.
    </div>
    <div v-else class="grid g2">
      <div v-for="a in installed" :key="a.id" class="card addon" style="cursor: pointer" @click="router.push(`/addons/${a.id}`)">
        <div class="spread">
          <div class="row"><span class="addon-mark"><Icon name="puzzle" :size="18" /></span><div><b>{{ $t(a.name) }}</b><div class="muted small">{{ a.version }}<template v-if="a.category"> · {{ $t(a.category) }}</template></div></div></div>
          <span class="badge" :class="a.enabled ? 'ok' : ''">{{ a.enabled ? $t('On') : $t('Off') }}</span>
        </div>
        <p class="muted" style="margin: 12px 0 0">{{ $t(a.description) }}</p>
        <div class="row small" style="margin-top: 12px">
          <span v-for="s in a.services" :key="s.unit" class="row" style="gap: 6px"><span class="dot" :class="{ ok: s.active === 'active', bad: s.active === 'failed' }" />{{ s.unit }}</span>
          <span v-if="byId[a.id] && catalog?.find((c) => c.id === a.id && newer(c.version, a.version))" class="badge brand">{{ $t('Update available') }}</span>
          <span v-if="a.source === 'local'" class="badge">{{ $t('Local') }}</span>
        </div>
      </div>
    </div>
  </template>

  <template v-else>
    <div v-if="loadingCatalog" class="card empty"><span class="spin" /> {{ $t('Loading the catalog...') }}</div>
    <div v-else-if="catalogError" class="note bad">{{ catalogError }}</div>
    <div v-else-if="catalog && !catalog.length" class="card empty">{{ $t('The catalog is empty.') }}</div>
    <div v-else class="grid g2">
      <div v-for="a in catalog" :key="a.id" class="card addon">
        <div class="spread">
          <div class="row"><span class="addon-mark"><Icon name="puzzle" :size="18" /></span><div><b>{{ $t(a.name) }}</b><div class="muted small">{{ a.version }}<template v-if="a.category"> · {{ $t(a.category) }}</template> · {{ size(a.size) }}</div></div></div>
          <template v-if="byId[a.id]">
            <button v-if="newer(a.version, byId[a.id].version)" class="btn sm primary" :disabled="!!busy" @click="confirm = a"><span v-if="busy === a.id" class="spin" />{{ $t('Update to {0}', [a.version]) }}</button>
            <span v-else class="badge ok">{{ $t('Installed') }}</span>
          </template>
          <button v-else-if="a.compatible" class="btn sm primary" :disabled="!!busy" @click="confirm = a"><span v-if="busy === a.id" class="spin" /><Icon v-else name="download" :size="15" />{{ $t('Install') }}</button>
          <span v-else class="badge warn">{{ $t('Not for this system') }}</span>
        </div>
        <p class="muted" style="margin: 12px 0 0">{{ $t(a.description) }}</p>
        <p v-if="a.requires?.length" class="small muted" style="margin: 8px 0 0">{{ $t('Needs {0}', [a.requires.map(nameOf).join(', ')]) }}</p>
      </div>
    </div>
  </template>

  <Modal v-if="confirm" :title="$t(byId[confirm.id] ? 'Update {0}' : 'Install {0}', [$t(confirm.name)])" @close="confirm = null">
    <div class="stack">
      <p style="margin: 0">{{ $t(confirm.description) }}</p>
      <div v-if="confirm.permissions?.length">
        <div class="small" style="font-weight: 600; margin-bottom: 6px">{{ $t('This addon will:') }}</div>
        <ul style="margin: 0; padding-left: 18px"><li v-for="p in confirm.permissions" :key="p">{{ $t(p) }}</li></ul>
      </div>
      <div v-if="missing(confirm).length" class="note warn">{{ $t('Install {0} first.', [missing(confirm).map(nameOf).join(', ')]) }}</div>
      <div class="note small">{{ $t('Addons run with full root access on this server. This one comes from the signed litePanel registry{0}.', [confirm.author ? $t(', by {0}', [confirm.author]) : '']) }}</div>
    </div>
    <template #foot>
      <button class="btn" @click="confirm = null">{{ $t('Cancel') }}</button>
      <button class="btn primary" :disabled="missing(confirm).length > 0" @click="install(confirm)">{{ byId[confirm.id] ? $t('Update') : $t('Install') }}</button>
    </template>
  </Modal>
  <Modal v-if="log" :title="log.title" wide @close="log = null"><pre>{{ log.text }}</pre></Modal>
</template>
