<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref } from 'vue'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import { get, post, attempt, confirmAction, ago, toast } from '../api'

const data = ref<any>(null)
const task = ref<any>(null)
const picked = ref<Set<string>>(new Set())
const review = ref(false)
const understood = ref(false)
let timer = 0

const safe = computed(() => (data.value?.packages || []).filter((p: any) => !p.risk))
const risky = computed(() => (data.value?.packages || []).filter((p: any) => p.risk))
const pickedRisky = computed(() => risky.value.filter((p: any) => picked.value.has(p.name)))
const running = computed(() => task.value?.status === 'running')

async function load() {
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
  start('/updates/apply', { packages: [...picked.value], confirm_risky: true })
}

async function reboot() {
  if (await confirmAction('Reboot server', 'Reboot the server now? Every site and service is down until it starts again.', 'Reboot')) attempt(() => post('/reboot'), 'The server is rebooting')
}
</script>

<template>
  <div class="page-head">
    <div><h1>Updates</h1><p>System package updates. Safe updates are selected for you; risky ones wait for your decision.</p></div>
    <div class="row">
      <button class="btn" :disabled="running" @click="start('/updates/check')"><Icon name="refresh" />Check now</button>
      <button class="btn primary" :disabled="running || !picked.size" @click="install"><Icon name="download" />Install selected ({{ picked.size }})</button>
    </div>
  </div>

  <div class="stack">
    <div v-if="running" class="note row"><span class="spin" />{{ task.title }}... this can take a few minutes.</div>
    <div v-else-if="task?.status === 'failed'" class="note bad"><b>{{ task.title }} failed.</b><pre style="margin-top: 8px">{{ task.log }}</pre></div>
    <div v-if="data?.reboot_required" class="note warn spread"><span>A reboot is needed to finish installing updates.</span><button class="btn sm" @click="reboot"><Icon name="power" :size="15" />Reboot</button></div>
    <div v-if="data?.repo_changes?.length" class="note warn">
      <b>A package source changed.</b> This often means it was moved or is no longer maintained. Check that you still trust it.
      <ul style="margin: 8px 0 0; padding-left: 18px"><li v-for="c in data.repo_changes" :key="c" class="small">{{ c }}</li></ul>
    </div>

    <div v-if="!data" class="card empty">Press Check now to look for updates.</div>
    <div v-else-if="!data.packages.length" class="card empty">Everything is up to date. Checked {{ ago(data.checked_at) }}.</div>
    <template v-else>
      <div v-if="risky.length" class="card flush">
        <div class="card-head">
          <div><h2>Needs your attention ({{ risky.length }})</h2><div class="muted small">Not selected by default. Install these when you can deal with a restart or a problem.</div></div>
          <button class="btn sm ghost" @click="pickAll(risky, pickedRisky.length < risky.length)">{{ pickedRisky.length < risky.length ? 'Select all' : 'Clear' }}</button>
        </div>
        <div class="table-wrap">
          <table>
            <tbody>
              <tr v-for="p in risky" :key="p.name" style="cursor: pointer" @click="toggle(p.name)">
                <td style="width: 36px"><input type="checkbox" :checked="picked.has(p.name)" @click.stop="toggle(p.name)" /></td>
                <td><b class="mono">{{ p.name }}</b><div class="small" style="color: var(--warn)">{{ p.risk }}</div></td>
                <td class="muted mono small">{{ p.from || '' }}</td>
                <td class="mono small">{{ p.version }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div v-if="safe.length" class="card flush">
        <div class="card-head">
          <div><h2>Safe updates ({{ safe.length }})</h2><div class="muted small">Routine updates. Checked {{ ago(data.checked_at) }}.</div></div>
          <button class="btn sm ghost" @click="pickAll(safe, safe.some((p: any) => !picked.has(p.name)))">{{ safe.some((p: any) => !picked.has(p.name)) ? 'Select all' : 'Clear' }}</button>
        </div>
        <div class="table-wrap">
          <table>
            <thead><tr><th></th><th>Package</th><th>Installed</th><th>New version</th></tr></thead>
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
    <div class="row"><button class="btn ghost" @click="reboot"><Icon name="power" />Reboot server</button></div>
  </div>

  <Modal v-if="review" title="Install risky updates?" @close="review = false">
    <div class="stack">
      <p style="margin: 0">You selected {{ pickedRisky.length }} update{{ pickedRisky.length === 1 ? '' : 's' }} that can restart services or cut off access:</p>
      <div class="note warn">
        <div v-for="p in pickedRisky" :key="p.name" style="margin-bottom: 6px"><b class="mono">{{ p.name }}</b><div class="small">{{ p.risk }}</div></div>
      </div>
      <p class="muted small" style="margin: 0">Make sure you have a backup or snapshot, and a way to reach the server if SSH stops working (for example your provider's console).</p>
      <label class="check"><input type="checkbox" v-model="understood" />I understand the risk and want to continue</label>
    </div>
    <template #foot>
      <button class="btn" @click="review = false">Cancel</button>
      <button class="btn danger solid" :disabled="!understood" @click="installAnyway">Install anyway</button>
    </template>
  </Modal>
</template>
