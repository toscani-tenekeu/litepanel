<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import Modal from '../Modal.vue'
import FileIcon from './FileIcon.vue'
import { get, post, toast, bytes } from '../../api'
import { t } from '../../i18n'

// What is inside an archive or disk image, with a choice of what to extract.
const props = defineProps<{ path: string }>()
const emit = defineEmits<{ close: []; done: [] }>()
const items = ref<any[]>([])
const more = ref(false)
const loading = ref(true)
const error = ref('')
const picked = ref<Set<string>>(new Set())
const filter = ref('')
const busy = ref(false)

onMounted(async () => {
  try {
    const r = await get(`/files/archive?path=${encodeURIComponent(props.path)}`)
    items.value = r.items
    more.value = r.more
  } catch (e: any) {
    error.value = e.message
  } finally {
    loading.value = false
  }
})
const shown = computed(() => (filter.value ? items.value.filter((i) => i.name.toLowerCase().includes(filter.value.toLowerCase())) : items.value))
const total = computed(() => items.value.reduce((n, i) => n + (i.dir ? 0 : i.size || 0), 0))
function toggle(n: string) {
  const s = new Set(picked.value)
  s.has(n) ? s.delete(n) : s.add(n)
  picked.value = s
}
async function extract(all: boolean) {
  busy.value = true
  try {
    const r = await post('/files/extract', { path: props.path, entries: all ? [] : [...picked.value] })
    toast(t('Extracted to {0}', [r.into]))
    emit('done')
  } catch (e: any) {
    toast(e.message, 'error')
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <Modal :title="path.split('/').pop() || path" wide @close="emit('close')">
    <div v-if="loading" class="empty"><span class="spin" /></div>
    <div v-else-if="error" class="note bad">{{ error }}</div>
    <template v-else>
      <div class="row" style="justify-content: space-between; margin-bottom: 0.75rem">
        <span class="muted small">{{ $t('{0} items, {1} unpacked', [items.length, bytes(total)]) }}<template v-if="more"> · {{ $t('showing the first 5000') }}</template></span>
        <input v-model="filter" type="search" :placeholder="$t('Filter')" style="width: 14rem" />
      </div>
      <div class="table-wrap archive-list">
        <table>
          <tbody>
            <tr v-for="it in shown" :key="it.name" class="fx-row" @click="toggle(it.name)">
              <td style="width: 32px"><input type="checkbox" :checked="picked.has(it.name)" @click.stop="toggle(it.name)" /></td>
              <td><span class="row" style="gap: 8px; flex-wrap: nowrap"><FileIcon :name="it.name" :dir="it.dir" :size="20" /><span class="mono small">{{ it.name }}</span></span></td>
              <td class="muted small" style="text-align: right">{{ it.dir ? '' : bytes(it.size) }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </template>
    <template #foot>
      <span class="muted small grow">{{ $t('Extracted into a new folder next to the archive, so nothing is overwritten.') }}</span>
      <button class="btn" :disabled="busy || !picked.size" @click="extract(false)">{{ $t('Extract selected ({0})', [picked.size]) }}</button>
      <button class="btn primary" :disabled="busy || !!error || loading" @click="extract(true)"><span v-if="busy" class="spin" />{{ $t('Extract all') }}</button>
    </template>
  </Modal>
</template>
