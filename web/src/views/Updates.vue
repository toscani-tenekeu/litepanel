<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref } from 'vue'
import Icon from '../components/Icon.vue'
import { get, post, attempt, confirmAction, ago, toast } from '../api'

const data = ref<any>(null)
const task = ref<any>(null)
let timer = 0

async function load() {
  data.value = await get('/updates')
}
onMounted(load)
onBeforeUnmount(() => clearTimeout(timer))

async function follow(id: number) {
  task.value = await get(`/tasks/${id}`)
  if (task.value.status === 'running') {
    timer = window.setTimeout(() => follow(id), 2000)
  } else {
    toast(task.value.status === 'done' ? task.value.title + ': done' : task.value.title + ' failed', task.value.status === 'done' ? 'ok' : 'error')
    load()
  }
}

async function run(path: string) {
  let r: any
  if (await attempt(async () => (r = await post(path)))) follow(r.task)
}

async function install() {
  if (await confirmAction('Install updates', 'Install all available package updates now? Services may restart.', 'Install')) run('/updates/apply')
}

async function reboot() {
  if (await confirmAction('Reboot server', 'Reboot the server now? Every site and service is down until it starts again.', 'Reboot')) attempt(() => post('/reboot'), 'The server is rebooting')
}
</script>

<template>
  <div class="page-head">
    <div><h1>Updates</h1><p>System package updates (apt or dnf).</p></div>
    <div class="row">
      <button class="btn" :disabled="task?.status === 'running'" @click="run('/updates/check')"><Icon name="refresh" />Check now</button>
      <button class="btn primary" :disabled="task?.status === 'running' || !data?.packages?.length" @click="install"><Icon name="download" />Install updates</button>
    </div>
  </div>
  <div class="stack">
    <div v-if="task?.status === 'running'" class="note row"><span class="spin" />{{ task.title }}... this can take a few minutes.</div>
    <div v-else-if="task?.status === 'failed'" class="note bad"><b>{{ task.title }} failed.</b><pre style="margin-top: 8px">{{ task.log }}</pre></div>
    <div v-if="data?.reboot_required" class="note warn spread"><span>A reboot is needed to finish installing updates.</span><button class="btn sm" @click="reboot"><Icon name="power" :size="15" />Reboot</button></div>

    <div class="card flush">
      <div class="card-head">
        <h2>{{ data ? `${data.packages.length} updates available` : 'Not checked yet' }}</h2>
        <span v-if="data" class="muted small">Checked {{ ago(data.checked_at) }}</span>
      </div>
      <div class="table-wrap" v-if="data?.packages?.length">
        <table>
          <thead><tr><th>Package</th><th>Installed</th><th>New version</th></tr></thead>
          <tbody><tr v-for="p in data.packages" :key="p.name"><td class="mono">{{ p.name }}</td><td class="muted mono">{{ p.from || '-' }}</td><td class="mono">{{ p.version }}</td></tr></tbody>
        </table>
      </div>
      <div v-else class="empty">{{ data ? 'Everything is up to date.' : 'Press Check now to look for updates.' }}</div>
    </div>
    <div class="row"><button class="btn ghost" @click="reboot"><Icon name="power" />Reboot server</button></div>
  </div>
</template>
