<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import { useRoute } from 'vue-router'
import { get, post, attempt, confirmAction } from '../api'

const list = ref<any[]>([])
const q = ref('')
const filter = ref(['failed', 'all'].includes(String(useRoute().query.filter)) ? String(useRoute().query.filter) : 'active')
const busy = ref('')
const logs = ref<{ unit: string; text: string } | null>(null)

async function load() {
  list.value = await get('/services')
}
onMounted(load)

const rows = computed(() =>
  list.value.filter((s) => (filter.value === 'all' || (filter.value === 'active' ? s.active === 'active' : s.active === 'failed')) && (!q.value || s.unit.includes(q.value) || s.description.toLowerCase().includes(q.value.toLowerCase()))),
)
const failed = computed(() => list.value.filter((s) => s.active === 'failed').length)

async function act(s: any, action: string) {
  if (!(await confirmAction(`${action[0].toUpperCase() + action.slice(1)} service`, `${action} ${s.unit}?`, action[0].toUpperCase() + action.slice(1)))) return
  busy.value = s.unit + action
  await attempt(() => post(`/services/${encodeURIComponent(s.unit)}/${action}`), `${s.unit}: ${action} done`)
  busy.value = ''
  load()
}

async function showLogs(s: any) {
  logs.value = { unit: s.unit, text: 'Loading...' }
  try {
    logs.value.text = (await get(`/services/${encodeURIComponent(s.unit)}/logs?lines=300`)).log || 'No log lines.'
  } catch (e: any) {
    logs.value.text = e.message
  }
}
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Services') }}</h1><p>{{ $t('systemd services on this server.') }}</p></div>
    <button class="btn" @click="load"><Icon name="refresh" />{{ $t('Refresh') }}</button>
  </div>
  <div v-thumb class="tabs">
    <button :class="{ on: filter === 'active' }" @click="filter = 'active'">{{ $t('Running') }}</button>
    <button :class="{ on: filter === 'failed' }" @click="filter = 'failed'">{{ $t('Failed ({0})', [failed]) }}</button>
    <button :class="{ on: filter === 'all' }" @click="filter = 'all'">{{ $t('All') }}</button>
  </div>
  <div class="card flush">
    <div class="card-head"><input v-model="q" class="search" :placeholder="$t('Search services')" /><span class="muted small">{{ $t('{0} services', [rows.length]) }}</span></div>
    <div class="table-wrap">
      <table>
        <thead><tr><th>{{ $t('Service') }}</th><th>{{ $t('State') }}</th><th>{{ $t('On boot') }}</th><th></th></tr></thead>
        <tbody>
          <tr v-for="s in rows" :key="s.unit">
            <td><b class="mono">{{ s.unit }}</b><div class="muted small">{{ s.description }}</div></td>
            <td><span class="row" style="gap: 6px"><span class="dot" :class="{ ok: s.sub === 'running', bad: s.active === 'failed' }" />{{ $t(s.sub) }}<span v-if="s.active === 'active' && s.sub === 'exited'" class="muted small">({{ $t('ran and finished') }})</span></span></td>
            <td><span class="badge" :class="s.enabled === 'enabled' ? 'ok' : ''">{{ s.enabled || '-' }}</span></td>
            <td class="actions">
              <button class="btn sm ghost" @click="showLogs(s)"><Icon name="file" :size="15" />{{ $t('Logs') }}</button>
              <!-- running: Restart + Stop. exited (oneshot): Run again. failed: Start, Restart, Reset failed. inactive: Start. -->
              <template v-if="s.active === 'active' && s.sub === 'exited'">
                <button class="btn sm" :disabled="!!busy" @click="act(s, 'restart')"><Icon name="refresh" :size="14" />{{ $t('Run again') }}</button>
              </template>
              <template v-else-if="s.active === 'active'">
                <button class="btn sm" :disabled="!!busy" @click="act(s, 'restart')"><Icon name="refresh" :size="14" />{{ $t('Restart') }}</button>
                <button v-if="!s.unit.startsWith('litepanel')" class="btn sm" :disabled="!!busy" @click="act(s, 'stop')"><Icon name="stop" :size="14" />{{ $t('Stop') }}</button>
              </template>
              <template v-else-if="s.active === 'failed'">
                <button class="btn sm" :disabled="!!busy" @click="act(s, 'start')"><Icon name="play" :size="14" />{{ $t('Start') }}</button>
                <button class="btn sm" :disabled="!!busy" @click="act(s, 'restart')"><Icon name="refresh" :size="14" />{{ $t('Restart') }}</button>
                <button class="btn sm ghost" :disabled="!!busy" @click="act(s, 'reset-failed')">{{ $t('Reset failed') }}</button>
              </template>
              <button v-else-if="s.active === 'inactive'" class="btn sm" :disabled="!!busy" @click="act(s, 'start')"><Icon name="play" :size="14" />{{ $t('Start') }}</button>
              <button v-if="s.enabled === 'disabled'" class="btn sm ghost" :disabled="!!busy" @click="act(s, 'enable')">{{ $t('Enable') }}</button>
              <button v-else-if="s.enabled === 'enabled' && !s.unit.startsWith('litepanel')" class="btn sm ghost" :disabled="!!busy" @click="act(s, 'disable')">{{ $t('Disable') }}</button>
            </td>
          </tr>
        </tbody>
      </table>
      <div v-if="!rows.length" class="empty">{{ $t('No services match.') }}</div>
    </div>
  </div>
  <Modal v-if="logs" :title="logs.unit" wide @close="logs = null"><pre>{{ logs.text }}</pre></Modal>
</template>
