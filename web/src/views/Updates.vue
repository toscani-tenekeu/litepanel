<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref } from 'vue'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import Logo from '../components/Logo.vue'
import { get, post, attempt, confirmAction, ago, toast, session, waitTask, newer } from '../api'
import { t } from '../i18n'

const data = ref<any>(null)
// System updates come with their addon; litePanel's own update is always here.
const sysOk = computed(() => !!session.file_tools?.includes('panel:updates'))
const task = ref<any>(null)
const picked = ref<Set<string>>(new Set())
const review = ref(false)
const understood = ref(false)
let timer = 0

const safe = computed(() => (data.value?.packages || []).filter((p: any) => !p.risk && p.level !== 'blocked'))
const risky = computed(() => (data.value?.packages || []).filter((p: any) => p.risk && p.level !== 'blocked'))
// Too dangerous to do from the panel: shown with the reason, never selectable.
const blocked = computed(() => (data.value?.packages || []).filter((p: any) => p.level === 'blocked'))
const password = ref('')

// litePanel itself: latest version, update, rollback (two versions kept).
const panel = ref<any>(null)
const panelAsk = ref<{ mode: 'update' | 'rollback'; version: string } | null>(null)
const panelPw = ref('')
const switching = ref('')
async function loadPanel() {
  try { panel.value = await get('/panel/version') } catch { panel.value = { error: true } }
}
onMounted(loadPanel)
async function switchPanel() {
  const a = panelAsk.value
  if (!a) return
  try {
    const r = await post(a.mode === 'update' ? '/panel/update' : '/panel/rollback', { version: a.version, password: panelPw.value })
    panelAsk.value = null
    panelPw.value = ''
    switching.value = r.to
    // The panel restarts; wait until it answers with the new version, then reload.
    const until = Date.now() + 180000
    const poll = async () => {
      try {
        const h = await fetch('/api/health').then((x) => x.json())
        if (h.version === r.to) return location.reload()
      } catch {}
      if (Date.now() < until) setTimeout(poll, 2000)
      else { switching.value = ''; toast('The panel did not come back with the new version. Check /var/log/litepanel-update.log on the server.', 'error') }
    }
    setTimeout(poll, 3000)
  } catch (e: any) {
    toast(e.message, 'error')
  }
}
// Addons: updates come from the catalog an addon was installed from (same logic as the Addons page).
const addons = ref<any[]>([])
const catalog = ref<any[]>([])
const addonBusy = ref('')
async function loadAddons() {
  try {
    addons.value = await get('/addons')
    catalog.value = (await get('/addons/catalog')).addons || []
  } catch {}
}
onMounted(loadAddons)
const addonUpdates = computed(() => {
  const by = Object.fromEntries(addons.value.map((a) => [a.id, a]))
  return catalog.value.filter((c) => by[c.id] && by[c.id].registry === c.registry && newer(c.version, by[c.id].version)).map((c) => ({ ...c, from: by[c.id].version }))
})
async function installAddon(a: any): Promise<boolean> {
  addonBusy.value = a.id
  let r: any
  if (!(await attempt(async () => (r = await post(`/addons/${a.id}/install`, { registry: a.registry }))))) { addonBusy.value = ''; return false }
  const job = await waitTask(r.task)
  addonBusy.value = ''
  if (job.status === 'done') { toast(t('{0} is installed', [a.name])); return true }
  task.value = job
  return false
}
async function updateAddon(a: any) { if (await installAddon(a)) await loadAddons() }
async function updateAllAddons() {
  const todo = [...addonUpdates.value]
  if (!(await confirmAction('Update all', t('Update {0}? They are installed one after the other.', [todo.map((a) => a.name).join(', ')]), 'Update all', false))) return
  for (const a of todo) if (!(await installAddon(a))) break
  await loadAddons()
}
const panelState = computed(() => (panel.value?.newer || addonUpdates.value.length ? 'update' : 'ok'))
const serverState = computed(() => {
  if (!data.value) return 'none'
  if (data.value.reboot_required || risky.value.length || blocked.value.length) return 'attn'
  return safe.value.length ? 'update' : 'ok'
})
const pickedRisky = computed(() => risky.value.filter((p: any) => picked.value.has(p.name)))
const running = computed(() => task.value?.status === 'running')

async function load() {
  if (!sysOk.value) return
  data.value = await get('/updates')
  // Safe updates are selected; risky ones wait for the admin.
  picked.value = new Set(safe.value.map((p: any) => p.name))
}
onMounted(load)
onBeforeUnmount(() => clearTimeout(timer))

function toggle(name: string) {
  const s = new Set(picked.value)
  s.has(name) ? s.delete(name) : s.add(name)
  picked.value = s
}
const pickAll = (list: any[], on: boolean) => {
  const s = new Set(picked.value)
  for (const p of list) on ? s.add(p.name) : s.delete(p.name)
  picked.value = s
}

async function follow(id: number) {
  task.value = await get(`/tasks/${id}`)
  if (task.value.status === 'running') {
    timer = window.setTimeout(() => follow(id), 2000)
  } else {
    toast(task.value.status === 'done' ? task.value.title + ': done' : task.value.title + ' failed', task.value.status === 'done' ? 'ok' : 'error')
    load()
  }
}

async function start(path: string, body: unknown = {}) {
  let r: any
  if (await attempt(async () => (r = await post(path, body)))) follow(r.task)
}

function install() {
  if (!picked.value.size) return
  if (pickedRisky.value.length) {
    understood.value = false
    review.value = true
    return
  }
  start('/updates/apply', { packages: [...picked.value] })
}

function installAnyway() {
  review.value = false
  start('/updates/apply', { packages: [...picked.value], confirm_risky: true, password: password.value })
  password.value = ''
}

async function reboot() {
  if (await confirmAction('Reboot server', 'Reboot the server now? Every site and service is down until it starts again.', 'Reboot')) attempt(() => post('/reboot'), 'The server is rebooting')
}
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Updates') }}</h1><p>{{ $t('Keep litePanel and the server up to date. Safe updates come first.') }}</p></div>
  </div>

  <div class="stack">
    <div v-if="running" class="note row"><span class="spin" />{{ $t('{0}... this can take a few minutes.', [task.title]) }}</div>
    <div v-else-if="task?.status === 'failed'" class="note bad"><b>{{ $t('{0} failed.', [task.title]) }}</b><pre class="mt-2">{{ task.log }}</pre></div>
    <div v-if="switching" class="note warn row"><span class="spin" />{{ $t('Switching litePanel to {0}. The panel restarts; this page reloads by itself.', [switching]) }}</div>

    <section class="card flush upd-sec">
      <div class="upd-head">
        <span class="upd-mark"><Logo :size="26" /></span>
        <div class="upd-title">
          <h2 class="m0">{{ $t('litePanel') }}</h2>
          <div class="small muted row"><span class="dot" :class="panelState === 'ok' ? 'ok' : 'warn'" />{{ panelState === 'ok' ? $t('Up to date') : $t('Update available') }}</div>
        </div>
        <div class="row">
          <select v-if="panel?.rollback?.length" class="rollback-pick" @change="($event.target as HTMLSelectElement).value && (panelAsk = { mode: 'rollback', version: ($event.target as HTMLSelectElement).value }); ($event.target as HTMLSelectElement).value = ''">
            <option value="">{{ $t('Roll back to…') }}</option>
            <option v-for="v in panel.rollback" :key="v" :value="v">{{ v }}</option>
          </select>
          <button class="btn" @click="loadPanel(); loadAddons()"><Icon name="refresh" :size="15" />{{ $t('Check') }}</button>
        </div>
      </div>
      <div class="table-wrap">
        <table>
          <tbody>
            <tr>
              <td><b>{{ $t('Panel') }}</b><div v-if="panel?.error" class="small muted">{{ $t('Could not check for a new version.') }}</div><div v-else-if="panel?.major && panel?.newer" class="small c-warn">{{ $t('This is a new major version. Read what changed before updating.') }}</div></td>
              <td class="mono small"><template v-if="panel?.newer"><span class="muted">{{ panel.current }}</span> &rarr; {{ panel.latest }}</template><template v-else>{{ panel?.current || '…' }}</template></td>
              <td class="small"><a v-if="panel?.newer" :href="`https://github.com/toscani-tenekeu/litepanel/releases/tag/v${panel.latest}`" target="_blank" rel="noopener">{{ $t('What changed') }}</a></td>
              <td class="right"><button v-if="panel?.newer" class="btn primary sm" :disabled="!!switching" @click="panelAsk = { mode: 'update', version: panel.latest }"><Icon name="download" :size="15" />{{ $t('Update litePanel') }}</button></td>
            </tr>
            <tr v-for="a in addonUpdates" :key="a.id">
              <td><b>{{ a.name }}</b><div class="small muted">{{ $t('Addon') }}</div></td>
              <td class="mono small"><span class="muted">{{ a.from }}</span> &rarr; {{ a.version }}</td>
              <td></td>
              <td class="right"><button class="btn sm" :disabled="!!addonBusy" @click="updateAddon(a)"><span v-if="addonBusy === a.id" class="spin" /><Icon v-else name="download" :size="15" />{{ $t('Update') }}</button></td>
            </tr>
          </tbody>
        </table>
      </div>
      <div v-if="addonUpdates.length > 1" class="upd-foot"><button class="btn" :disabled="!!addonBusy" @click="updateAllAddons"><Icon name="download" :size="15" />{{ $t('Update all addons ({0})', [addonUpdates.length]) }}</button></div>
    </section>

    <section class="card flush upd-sec">
      <div class="upd-head">
        <span class="upd-mark"><Icon name="server" :size="22" /></span>
        <div class="upd-title">
          <h2 class="m0">{{ $t('Server') }}</h2>
          <div class="small muted row">
            <template v-if="!sysOk || !data"><span class="dot" />{{ $t('Not checked yet') }}</template>
            <template v-else><span class="dot" :class="serverState === 'ok' ? 'ok' : serverState === 'attn' ? 'bad' : 'warn'" />{{ serverState === 'ok' ? $t('Up to date') : serverState === 'attn' ? $t('Needs attention') : $t('Update available') }}</template>
            <template v-if="data"><span>&middot;</span>{{ $t('Checked {0}.', [ago(data.checked_at)]) }}</template>
          </div>
        </div>
        <div v-if="sysOk" class="row">
          <button class="btn" :disabled="running" @click="start('/updates/check')"><Icon name="refresh" />{{ $t('Check now') }}</button>
          <button v-if="pickedRisky.length" class="btn" :disabled="running" @click="install"><Icon name="download" />{{ $t('Install selected ({0})', [picked.size]) }}</button>
          <button v-if="safe.length" class="btn primary" :disabled="running" @click="start('/updates/apply', { packages: safe.map((p: any) => p.name) })"><span v-if="running" class="spin" /><Icon v-else name="download" />{{ $t('Update all safe ({0})', [safe.length]) }}</button>
        </div>
      </div>

      <div v-if="data?.reboot_required" class="note warn spread upd-note"><span>{{ $t('A reboot is needed to finish installing updates.') }}</span><button class="btn sm" @click="reboot"><Icon name="power" :size="15" />{{ $t('Reboot') }}</button></div>
      <div v-if="data?.repo_changes?.length" class="note warn upd-note">
        <b>{{ $t('A package source changed.') }}</b> {{ $t('This often means it was moved or is no longer maintained. Check that you still trust it.') }}
        <ul class="m0 mt-2 list-pad"><li v-for="c in data.repo_changes" :key="c" class="small">{{ c }}</li></ul>
      </div>

      <div v-if="!sysOk" class="empty">{{ $t('System package updates need the System updates addon.') }} <router-link to="/addons">{{ $t('Open the catalog') }}</router-link></div>
      <div v-else-if="!data" class="empty">{{ $t('Press Check now to look for updates.') }}</div>
      <div v-else-if="!data.packages.length" class="empty">{{ $t('Everything is up to date. Checked {0}.', [ago(data.checked_at)]) }}</div>
      <template v-else>
        <div v-if="safe.length" class="upd-group">
          <div class="card-head">
            <div><h3 class="m0">{{ $t('Safe updates ({0})', [safe.length]) }}</h3><div class="muted small">{{ $t('Routine updates. No restart needed.') }}</div></div>
            <button class="btn sm ghost" @click="pickAll(safe, safe.some((p: any) => !picked.has(p.name)))">{{ safe.some((p: any) => !picked.has(p.name)) ? $t('Select all') : $t('Clear') }}</button>
          </div>
          <div class="table-wrap">
            <table>
              <thead><tr><th></th><th>{{ $t('Package') }}</th><th>{{ $t('Installed') }}</th><th>{{ $t('New version') }}</th></tr></thead>
              <tbody>
                <tr class="pointer" v-for="p in safe" :key="p.name" @click="toggle(p.name)">
                  <td class="w-check"><input type="checkbox" :checked="picked.has(p.name)" @click.stop="toggle(p.name)" /></td>
                  <td class="mono">{{ p.name }}</td>
                  <td class="muted mono small">{{ p.from || '-' }}</td>
                  <td class="mono small">{{ p.version }}</td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <div v-if="risky.length" class="upd-group">
          <div class="card-head">
            <div><h3 class="m0">{{ $t('Needs your attention ({0})', [risky.length]) }}</h3><div class="muted small">{{ $t('Not selected by default. Install these when you can deal with a restart or a problem.') }}</div></div>
            <button class="btn sm ghost" @click="pickAll(risky, pickedRisky.length < risky.length)">{{ pickedRisky.length < risky.length ? $t('Select all') : $t('Clear') }}</button>
          </div>
          <div class="table-wrap">
            <table>
              <tbody>
                <tr class="pointer" v-for="p in risky" :key="p.name" @click="toggle(p.name)">
                  <td class="w-check"><input type="checkbox" :checked="picked.has(p.name)" @click.stop="toggle(p.name)" /></td>
                  <td><b class="mono">{{ p.name }}</b><div class="small c-warn">{{ $t(p.risk) }}</div></td>
                  <td class="muted mono small">{{ p.from || '' }}</td>
                  <td class="mono small">{{ p.version }}</td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <div v-if="blocked.length" class="upd-group">
          <div class="card-head">
            <div><h3 class="m0">{{ $t('Blocked ({0})', [blocked.length]) }}</h3><div class="muted small">{{ $t('Too risky to install from the panel. Each one says why and what to do instead.') }}</div></div>
          </div>
          <div class="table-wrap">
            <table>
              <tbody>
                <tr v-for="p in blocked" :key="p.name">
                  <td class="w-check"><Icon name="lock" :size="16" /></td>
                  <td><b class="mono">{{ p.name }}</b><div class="small c-bad">{{ $t(p.blocked) }}</div></td>
                  <td class="muted mono small">{{ p.from || '' }}</td>
                  <td class="mono small">{{ p.version }}</td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </template>
      <div class="upd-foot"><button class="btn ghost" @click="reboot"><Icon name="power" />{{ $t('Reboot server') }}</button></div>
    </section>
  </div>

  <Modal v-if="review" :title="$t('Install risky updates?')" @close="review = false">
    <div class="stack">
      <p class="m0">{{ $t(pickedRisky.length === 1 ? 'You selected {0} update that can restart services or cut off access:' : 'You selected {0} updates that can restart services or cut off access:', [pickedRisky.length]) }}</p>
      <div class="note warn">
        <div v-for="p in pickedRisky" :key="p.name" style="margin-bottom: 6px"><b class="mono">{{ p.name }}</b><div class="small">{{ $t(p.risk) }}</div></div>
      </div>
      <p class="muted small m0">{{ $t('Make sure you have a backup or snapshot, and a way to reach the server if SSH stops working (for example your provider\'s console).') }}</p>
      <label class="check"><input type="checkbox" v-model="understood" />{{ $t('I understand the risk and want to continue') }}</label>
      <label class="field"><span>{{ $t('Your password, to confirm') }}</span><input v-model="password" type="password" autocomplete="current-password" /></label>
    </div>
    <template #foot>
      <button class="btn" @click="review = false">{{ $t('Cancel') }}</button>
      <button class="btn danger solid" :disabled="!understood || !password" @click="installAnyway">{{ $t('Install anyway') }}</button>
    </template>
  </Modal>

  <Modal v-if="panelAsk" :title="panelAsk.mode === 'update' ? $t('Update litePanel to {0}?', [panelAsk.version]) : $t('Roll back litePanel to {0}?', [panelAsk.version])" @close="panelAsk = null">
    <form id="pw" class="form" @submit.prevent="switchPanel">
      <p class="m0">{{ panelAsk.mode === 'update' ? $t('The panel downloads the new version, checks it, keeps the current one for a rollback, and restarts (a few seconds). Accounts, sites and addons are not touched.') : $t('The panel goes back to {0} and restarts. The version running now is kept, so you can come back to it.', [panelAsk.version]) }}</p>
      <label class="field"><span>{{ $t('Your password, to confirm') }}</span><input v-model="panelPw" type="password" autocomplete="current-password" autofocus required /></label>
    </form>
    <template #foot>
      <button class="btn" @click="panelAsk = null">{{ $t('Cancel') }}</button>
      <button class="btn primary" form="pw" :disabled="!panelPw">{{ panelAsk.mode === 'update' ? $t('Update') : $t('Roll back') }}</button>
    </template>
  </Modal>
</template>
