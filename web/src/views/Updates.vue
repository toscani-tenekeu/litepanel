<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref } from 'vue'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import { get, post, attempt, confirmAction, ago, toast, session } from '../api'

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
    <div><h1>{{ $t('Updates') }}</h1><p>{{ $t('System package updates. Safe updates are selected for you; risky ones wait for your decision.') }}</p></div>
    <div v-if="sysOk" class="row">
      <button class="btn" :disabled="running" @click="start('/updates/check')"><Icon name="refresh" />{{ $t('Check now') }}</button>
      <button class="btn primary" :disabled="running || !picked.size" @click="install"><Icon name="download" />{{ $t('Install selected ({0})', [picked.size]) }}</button>
    </div>
  </div>

  <div class="stack">
    <div v-if="running" class="note row"><span class="spin" />{{ $t('{0}... this can take a few minutes.', [task.title]) }}</div>
    <div v-else-if="task?.status === 'failed'" class="note bad"><b>{{ $t('{0} failed.', [task.title]) }}</b><pre style="margin-top: 8px">{{ task.log }}</pre></div>
    <div v-if="data?.reboot_required" class="note warn spread"><span>{{ $t('A reboot is needed to finish installing updates.') }}</span><button class="btn sm" @click="reboot"><Icon name="power" :size="15" />{{ $t('Reboot') }}</button></div>
    <div v-if="data?.repo_changes?.length" class="note warn">
      <b>{{ $t('A package source changed.') }}</b> {{ $t('This often means it was moved or is no longer maintained. Check that you still trust it.') }}
      <ul style="margin: 8px 0 0; padding-left: 18px"><li v-for="c in data.repo_changes" :key="c" class="small">{{ c }}</li></ul>
    </div>

    <div v-if="switching" class="note warn row"><span class="spin" />{{ $t('Switching litePanel to {0}. The panel restarts; this page reloads by itself.', [switching]) }}</div>
    <div class="card spread">
      <div>
        <h2 style="margin: 0">{{ $t('litePanel {0}', [panel?.current || '…']) }}</h2>
        <div class="muted small">
          <template v-if="panel?.error">{{ $t('Could not check for a new version.') }}</template>
          <template v-else-if="panel?.newer">{{ $t('Version {0} is available.', [panel.latest]) }} <a :href="`https://github.com/toscani-tenekeu/litepanel/releases/tag/v${panel.latest}`" target="_blank" rel="noopener">{{ $t('What changed') }}</a></template>
          <template v-else-if="panel">{{ $t('This is the latest version.') }}</template>
        </div>
        <div v-if="panel?.major && panel?.newer" class="small" style="color: var(--warn)">{{ $t('This is a new major version. Read what changed before updating.') }}</div>
      </div>
      <div class="row">
        <select v-if="panel?.rollback?.length" class="rollback-pick" @change="($event.target as HTMLSelectElement).value && (panelAsk = { mode: 'rollback', version: ($event.target as HTMLSelectElement).value }); ($event.target as HTMLSelectElement).value = ''">
          <option value="">{{ $t('Roll back to…') }}</option>
          <option v-for="v in panel.rollback" :key="v" :value="v">{{ v }}</option>
        </select>
        <button class="btn" @click="loadPanel"><Icon name="refresh" :size="15" />{{ $t('Check') }}</button>
        <button class="btn primary" :disabled="!panel?.newer" @click="panelAsk = { mode: 'update', version: panel.latest }"><Icon name="download" :size="15" />{{ panel?.newer ? $t('Update to {0}', [panel.latest]) : $t('Up to date') }}</button>
      </div>
    </div>

    <div v-if="!sysOk" class="card empty">{{ $t('System package updates need the System updates addon.') }} <router-link to="/addons">{{ $t('Open the catalog') }}</router-link></div>
    <div v-else-if="!data" class="card empty">{{ $t('Press Check now to look for updates.') }}</div>
    <div v-else-if="!data.packages.length" class="card empty">{{ $t('Everything is up to date. Checked {0}.', [ago(data.checked_at)]) }}</div>
    <template v-else>
      <div v-if="risky.length" class="card flush">
        <div class="card-head">
          <div><h2>{{ $t('Needs your attention ({0})', [risky.length]) }}</h2><div class="muted small">{{ $t('Not selected by default. Install these when you can deal with a restart or a problem.') }}</div></div>
          <button class="btn sm ghost" @click="pickAll(risky, pickedRisky.length < risky.length)">{{ pickedRisky.length < risky.length ? $t('Select all') : $t('Clear') }}</button>
        </div>
        <div class="table-wrap">
          <table>
            <tbody>
              <tr v-for="p in risky" :key="p.name" style="cursor: pointer" @click="toggle(p.name)">
                <td style="width: 36px"><input type="checkbox" :checked="picked.has(p.name)" @click.stop="toggle(p.name)" /></td>
                <td><b class="mono">{{ p.name }}</b><div class="small" style="color: var(--warn)">{{ $t(p.risk) }}</div></td>
                <td class="muted mono small">{{ p.from || '' }}</td>
                <td class="mono small">{{ p.version }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div v-if="blocked.length" class="card flush">
        <div class="card-head">
          <div><h2>{{ $t('Blocked ({0})', [blocked.length]) }}</h2><div class="muted small">{{ $t('Too risky to install from the panel. Each one says why and what to do instead.') }}</div></div>
        </div>
        <div class="table-wrap">
          <table>
            <tbody>
              <tr v-for="p in blocked" :key="p.name">
                <td style="width: 36px"><Icon name="lock" :size="16" /></td>
                <td><b class="mono">{{ p.name }}</b><div class="small" style="color: var(--bad)">{{ $t(p.blocked) }}</div></td>
                <td class="muted mono small">{{ p.from || '' }}</td>
                <td class="mono small">{{ p.version }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div v-if="safe.length" class="card flush">
        <div class="card-head">
          <div><h2>{{ $t('Safe updates ({0})', [safe.length]) }}</h2><div class="muted small">{{ $t('Routine updates. Checked {0}.', [ago(data.checked_at)]) }}</div></div>
          <button class="btn sm ghost" @click="pickAll(safe, safe.some((p: any) => !picked.has(p.name)))">{{ safe.some((p: any) => !picked.has(p.name)) ? $t('Select all') : $t('Clear') }}</button>
        </div>
        <div class="table-wrap">
          <table>
            <thead><tr><th></th><th>{{ $t('Package') }}</th><th>{{ $t('Installed') }}</th><th>{{ $t('New version') }}</th></tr></thead>
            <tbody>
              <tr v-for="p in safe" :key="p.name" style="cursor: pointer" @click="toggle(p.name)">
                <td style="width: 36px"><input type="checkbox" :checked="picked.has(p.name)" @click.stop="toggle(p.name)" /></td>
                <td class="mono">{{ p.name }}</td>
                <td class="muted mono small">{{ p.from || '-' }}</td>
                <td class="mono small">{{ p.version }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>
    </template>
    <div class="row"><button class="btn ghost" @click="reboot"><Icon name="power" />{{ $t('Reboot server') }}</button></div>
  </div>

  <Modal v-if="review" :title="$t('Install risky updates?')" @close="review = false">
    <div class="stack">
      <p style="margin: 0">{{ $t(pickedRisky.length === 1 ? 'You selected {0} update that can restart services or cut off access:' : 'You selected {0} updates that can restart services or cut off access:', [pickedRisky.length]) }}</p>
      <div class="note warn">
        <div v-for="p in pickedRisky" :key="p.name" style="margin-bottom: 6px"><b class="mono">{{ p.name }}</b><div class="small">{{ $t(p.risk) }}</div></div>
      </div>
      <p class="muted small" style="margin: 0">{{ $t('Make sure you have a backup or snapshot, and a way to reach the server if SSH stops working (for example your provider\'s console).') }}</p>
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
      <p style="margin: 0">{{ panelAsk.mode === 'update' ? $t('The panel downloads the new version, checks it, keeps the current one for a rollback, and restarts (a few seconds). Accounts, sites and addons are not touched.') : $t('The panel goes back to {0} and restarts. The version running now is kept, so you can come back to it.', [panelAsk.version]) }}</p>
      <label class="field"><span>{{ $t('Your password, to confirm') }}</span><input v-model="panelPw" type="password" autocomplete="current-password" autofocus required /></label>
    </form>
    <template #foot>
      <button class="btn" @click="panelAsk = null">{{ $t('Cancel') }}</button>
      <button class="btn primary" form="pw" :disabled="!panelPw">{{ panelAsk.mode === 'update' ? $t('Update') : $t('Roll back') }}</button>
    </template>
  </Modal>
</template>
