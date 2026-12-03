<script setup lang="ts">
import { t } from '../i18n'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import Modal from '../components/Modal.vue'
import Icon from '../components/Icon.vue'
import { get, post, date, attempt, confirmAction, session, inUrl, copy } from '../api'
import { refreshRunning } from '../tasks'

// Every long job, its state and how long it took. Running ones can be stopped.
const list = ref<any[]>([])
const isAdmin = computed(() => session.user?.role === 'admin')
const open = ref<any>(null)
const filter = inUrl('filter', 'all', ['all', 'failed'])
const shownList = computed(() => (filter.value === 'failed' ? list.value.filter((x) => x.status === 'failed') : list.value))
const failedCount = computed(() => list.value.filter((x) => x.status === 'failed').length)
const now = ref(Date.now() / 1000)
let timer = 0

async function load() {
  list.value = await get('/tasks')
  if (open.value) open.value = await get(`/tasks/${open.value.id}`)
  refreshRunning()
}
onMounted(() => {
  load()
  // Refresh while something runs.
  timer = window.setInterval(() => {
    now.value = Date.now() / 1000
    if (list.value.some((t) => t.status === 'running' || t.status === 'queued')) load()
  }, 2000)
})
onBeforeUnmount(() => clearInterval(timer))

const show = async (t: any) => (open.value = await get(`/tasks/${t.id}`))
const cls = (s: string) => (s === 'done' ? 'ok' : s === 'failed' ? 'bad' : s === 'cancelled' ? 'warn' : 'brand')
const running = computed(() => list.value.filter((t) => t.status === 'running' || t.status === 'queued').length)

function took(t: any) {
  const end = t.finished_at || now.value
  const s = Math.max(0, Math.round(end - t.created_at))
  return s < 60 ? `${s} s` : s < 3600 ? `${Math.floor(s / 60)} min ${s % 60} s` : `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`
}

async function stop(job: any) {
  if (!(await confirmAction('Stop task', t('Stop "{0}"? What it was running is stopped at once; a half-done job may need to be run again.', [job.title]), 'Stop'))) return
  if (await attempt(() => post(`/tasks/${job.id}/cancel`), 'Task stopped')) load()
}
</script>

<template>
  <div class="page-head">
    <div>
      <h1>{{ $t('Tasks') }}</h1>
      <p>{{ running ? $t('{0} running. You can stop any of them.', [running]) : $t('Long jobs such as installs, updates and certificates.') }}</p>
    </div>
    <button class="btn" @click="load"><Icon name="refresh" />{{ $t('Refresh') }}</button>
  </div>
  <div v-thumb class="tabs">
    <button :class="{ on: filter === 'all' }" @click="filter = 'all'">{{ $t('All') }}</button>
    <button :class="{ on: filter === 'failed' }" @click="filter = 'failed'">{{ $t('Failed ({0})', [failedCount]) }}</button>
  </div>
  <div class="card flush">
    <div class="table-wrap">
      <table>
        <thead><tr><th>{{ $t('Task') }}</th><th>{{ $t('Status') }}</th><th v-if="isAdmin">{{ $t('Started by') }}</th><th>{{ $t('Started') }}</th><th>{{ $t('Duration') }}</th><th></th></tr></thead>
        <tbody>
          <tr class="pointer" v-for="t in shownList" :key="t.id" @click="show(t)">
            <td><b>{{ t.title }}</b></td>
            <td><span class="badge" :class="cls(t.status)"><span v-if="t.status === 'running'" class="spin" style="width: 10px; height: 10px" />{{ $t(t.status) }}</span></td>
            <td v-if="isAdmin">{{ t.created_by }}</td>
            <td class="muted small">{{ date(t.created_at) }}</td>
            <td class="muted small">{{ took(t) }}</td>
            <td class="actions">
              <button v-if="t.status === 'running' || t.status === 'queued'" class="btn sm danger" @click.stop="stop(t)"><Icon name="stop" :size="15" />{{ $t('Stop') }}</button>
            </td>
          </tr>
        </tbody>
      </table>
      <div v-if="!shownList.length" class="empty">{{ list.length ? $t('No failed task.') : $t('No tasks yet.') }}</div>
    </div>
  </div>
  <Modal v-if="open" :title="open.title" wide @close="open = null">
    <p class="row"><span class="badge" :class="cls(open.status)">{{ $t(open.status) }}</span><span class="muted small">{{ took(open) }}</span></p>
    <pre>{{ open.log || (open.status === 'running' ? $t('Running… the output shows when it ends.') : $t('No output.')) }}</pre>
    <template #foot>
      <button v-if="open.log" class="btn" @click="copy(open.log)"><Icon name="copy" />{{ $t('Copy log') }}</button>
      <button v-if="open.status === 'running'" class="btn danger" @click="stop(open)"><Icon name="stop" />{{ $t('Stop') }}</button>
    </template>
  </Modal>
</template>
