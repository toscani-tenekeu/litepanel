<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import Icon from '../Icon.vue'

// A right-click menu: kept on screen, closes on Escape, outside click or scroll.
export interface MenuItem {
  label?: string
  icon?: string
  keys?: string
  danger?: boolean
  disabled?: boolean
  sep?: boolean
  run?: () => void
}
const props = defineProps<{ x: number; y: number; items: MenuItem[] }>()
const emit = defineEmits<{ close: [] }>()
const el = ref<HTMLDivElement>()
const pos = ref({ left: props.x, top: props.y })

function close() {
  emit('close')
}
function pick(it: MenuItem) {
  if (it.disabled || it.sep) return
  close()
  it.run?.()
}
function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') close()
}
onMounted(async () => {
  await nextTick()
  const r = el.value!.getBoundingClientRect()
  pos.value = {
    left: Math.max(8, Math.min(props.x, window.innerWidth - r.width - 8)),
    top: Math.max(8, Math.min(props.y, window.innerHeight - r.height - 8)),
  }
  el.value?.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus()
  window.addEventListener('keydown', onKey)
  window.addEventListener('resize', close)
  window.addEventListener('scroll', close, true)
})
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKey)
  window.removeEventListener('resize', close)
  window.removeEventListener('scroll', close, true)
})
</script>

<template>
  <Teleport to="body">
    <div class="ctx-scrim" @mousedown="close" @contextmenu.prevent="close" />
    <div ref="el" class="ctx-menu" role="menu" :style="{ left: pos.left + 'px', top: pos.top + 'px' }" @contextmenu.prevent>
      <template v-for="(it, i) in items" :key="i">
        <div v-if="it.sep" class="ctx-sep" />
        <button v-else role="menuitem" :disabled="it.disabled" :class="{ danger: it.danger }" @click="pick(it)">
          <Icon v-if="it.icon" :name="it.icon" :size="16" /><span v-else class="ctx-gap" />
          <span class="grow">{{ $t(it.label || '') }}</span>
          <kbd v-if="it.keys">{{ it.keys }}</kbd>
        </button>
      </template>
    </div>
  </Teleport>
</template>
