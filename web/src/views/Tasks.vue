<script setup lang="ts">
import { onMounted, ref } from 'vue'
import Modal from '../components/Modal.vue'
import Icon from '../components/Icon.vue'
import { get, date } from '../api'

const list = ref<any[]>([])
const open = ref<any>(null)
const load = async () => (list.value = await get('/tasks'))
onMounted(load)
const show = async (t: any) => (open.value = await get(`/tasks/${t.id}`))
const cls = (s: string) => (s === 'done' ? 'ok' : s === 'failed' ? 'bad' : 'brand')
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Tasks') }}</h1><p>{{ $t('Long jobs such as updates and certificates.') }}</p></div>
    <button class="btn" @click="load"><Icon name="refresh" />{{ $t('Refresh') }}</button>
  </div>
  <div class="card flush">
    <div class="table-wrap">
      <table>
        <thead><tr><th>{{ $t('Task') }}</th><th>{{ $t('Status') }}</th><th>{{ $t('Started by') }}</th><th>{{ $t('Started') }}</th><th>{{ $t('Finished') }}</th></tr></thead>
        <tbody>
          <tr v-for="t in list" :key="t.id" style="cursor: pointer" @click="show(t)">
            <td><b>{{ t.title }}</b></td>
            <td><span class="badge" :class="cls(t.status)">{{ $t(t.status) }}</span></td>
            <td>{{ t.created_by }}</td>
            <td class="muted small">{{ date(t.created_at) }}</td>
            <td class="muted small">{{ date(t.finished_at) }}</td>
          </tr>
        </tbody>
      </table>
      <div v-if="!list.length" class="empty">{{ $t('No tasks yet.') }}</div>
    </div>
  </div>
  <Modal v-if="open" :title="open.title" wide @close="open = null"><pre>{{ open.log || $t('No output.') }}</pre></Modal>
</template>
