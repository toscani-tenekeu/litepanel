<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { session, get, date } from '../api'

const list = ref<any[]>([])
const q = ref('')
const more = ref(false)

async function load(append = false) {
  const before = append && list.value.length ? list.value[list.value.length - 1].id : ''
  const rows = await get(`/audit?q=${encodeURIComponent(q.value)}${before ? '&before=' + before : ''}`)
  list.value = append ? [...list.value, ...rows] : rows
  more.value = rows.length === 100
}
onMounted(() => load())
const label = (a: string) => a.replace(/_/g, ' ')
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Activity') }}</h1><p>{{ session.user?.role === 'admin' ? $t('Everything done in the panel.') : $t('What you and your accounts did in the panel.') }}</p></div>
  </div>
  <div class="card flush">
    <div class="card-head">
      <form class="row" @submit.prevent="load()"><input v-model="q" class="search" :placeholder="$t('Search by user, action or IP')" /></form>
    </div>
    <div class="table-wrap">
      <table>
        <thead><tr><th>{{ $t('When') }}</th><th>{{ $t('Who') }}</th><th>{{ $t('Action') }}</th><th>{{ $t('Target') }}</th><th>{{ $t('IP') }}</th></tr></thead>
        <tbody>
          <tr v-for="a in list" :key="a.id">
            <td class="muted small" style="white-space: nowrap">{{ date(a.ts) }}</td>
            <td><b>{{ a.actor }}</b><span v-if="a.as_user" class="muted small"> {{ $t('as {0}', [a.as_user]) }}</span></td>
            <td>{{ $t(label(a.action)) }}</td>
            <td>{{ a.target }}</td>
            <td class="mono muted">{{ a.ip }}</td>
          </tr>
        </tbody>
      </table>
      <div v-if="!list.length" class="empty">{{ $t('Nothing yet.') }}</div>
    </div>
  </div>
  <div v-if="more" style="margin-top: 12px"><button class="btn" @click="load(true)">{{ $t('Load more') }}</button></div>
</template>
