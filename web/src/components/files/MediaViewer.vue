<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import Icon from '../Icon.vue'
import { kindOf } from './kinds'

// Media preview (Media preview addon): images with zoom and next/previous, video and
// audio players, PDF. Files come from /api/files/raw, which serves them sandboxed.
const props = defineProps<{ dir: string; names: string[]; start: string }>()
const emit = defineEmits<{ close: []; download: [string] }>()
const i = ref(Math.max(0, props.names.indexOf(props.start)))
const zoom = ref(1)
const name = computed(() => props.names[i.value])
const kind = computed(() => (name.value.toLowerCase().endsWith('.pdf') ? 'pdf' : kindOf(name.value)))
const src = computed(() => `/api/files/raw?path=${encodeURIComponent(props.dir ? `${props.dir}/${name.value}` : name.value)}`)
watch(i, () => (zoom.value = 1))

const go = (d: number) => (i.value = (i.value + d + props.names.length) % props.names.length)
function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') emit('close')
  else if (e.key === 'ArrowRight') go(1)
  else if (e.key === 'ArrowLeft') go(-1)
  else if (e.key === '+' || e.key === '=') zoom.value = Math.min(8, zoom.value * 1.25)
  else if (e.key === '-') zoom.value = Math.max(0.1, zoom.value / 1.25)
  else return
  e.preventDefault()
  e.stopPropagation()
}
function wheel(e: WheelEvent) {
  if (kind.value !== 'image' || !e.ctrlKey) return
  e.preventDefault()
  zoom.value = Math.min(8, Math.max(0.1, zoom.value * (e.deltaY < 0 ? 1.1 : 1 / 1.1)))
}
onMounted(() => window.addEventListener('keydown', onKey, true))
onBeforeUnmount(() => window.removeEventListener('keydown', onKey, true))
</script>

<template>
  <Teleport to="body">
    <div class="viewer" role="dialog" :aria-label="name" @click.self="emit('close')">
      <div class="viewer-bar">
        <span class="viewer-name">{{ name }}</span>
        <span class="muted small">{{ i + 1 }} / {{ names.length }}</span>
        <span class="grow" />
        <template v-if="kind === 'image'">
          <button class="btn sm ghost icon" :title="$t('Zoom out')" @click="zoom = Math.max(0.1, zoom / 1.25)">−</button>
          <button class="btn sm ghost" style="min-width: 3.5rem" @click="zoom = 1">{{ Math.round(zoom * 100) }}%</button>
          <button class="btn sm ghost icon" :title="$t('Zoom in')" @click="zoom = Math.min(8, zoom * 1.25)">+</button>
        </template>
        <button class="btn sm ghost icon" :title="$t('Download')" @click="emit('download', name)"><Icon name="download" :size="16" /></button>
        <button class="btn sm ghost icon" :title="$t('Close')" @click="emit('close')"><Icon name="x" :size="18" /></button>
      </div>
      <div class="viewer-stage" @click.self="emit('close')" @wheel="wheel">
        <img v-if="kind === 'image'" :key="src" :src="src" :alt="name" :style="{ transform: `scale(${zoom})` }" draggable="false" />
        <video v-else-if="kind === 'video'" :key="src" :src="src" controls autoplay playsinline />
        <div v-else-if="kind === 'audio'" class="viewer-audio"><Icon name="file" :size="48" /><b>{{ name }}</b><audio :key="src" :src="src" controls autoplay /></div>
        <iframe v-else-if="kind === 'pdf'" :key="src" :src="src" class="viewer-pdf" :title="name" />
      </div>
      <button v-if="names.length > 1" class="viewer-nav prev" :aria-label="$t('Previous')" @click="go(-1)"><Icon name="chevron" :size="22" style="transform: rotate(180deg)" /></button>
      <button v-if="names.length > 1" class="viewer-nav next" :aria-label="$t('Next')" @click="go(1)"><Icon name="chevron" :size="22" /></button>
    </div>
  </Teleport>
</template>
