<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import Icon from './Icon.vue'
const props = defineProps<{ title: string; wide?: boolean }>()
const emit = defineEmits<{ close: [] }>()
const root = ref<HTMLElement>()
// Esc closes the top dialog, wherever the focus is. The first field gets the focus.
const onKey = (e: KeyboardEvent) => {
  if (e.key !== 'Escape' || e.defaultPrevented) return
  const all = document.querySelectorAll('.overlay')
  if (all[all.length - 1] === root.value) emit('close')
}
onMounted(() => {
  document.addEventListener('keydown', onKey)
  const f = root.value?.querySelector<HTMLElement>('.modal-body input:not([type=checkbox]):not([type=hidden]), .modal-body select, .modal-body textarea')
  if (f) f.focus()
})
onBeforeUnmount(() => document.removeEventListener('keydown', onKey))
</script>

<template>
  <div ref="root" class="overlay" @mousedown.self="emit('close')">
    <div class="modal" :class="{ wide: props.wide }" role="dialog" aria-modal="true">
      <div class="modal-head">
        <h2>{{ $t(props.title) }}</h2>
        <button class="btn ghost icon sm" @click="emit('close')" :aria-label="$t('Close')"><Icon name="x" /></button>
      </div>
      <div class="modal-body"><slot /></div>
      <div class="modal-foot" v-if="$slots.foot"><slot name="foot" /></div>
    </div>
  </div>
</template>
