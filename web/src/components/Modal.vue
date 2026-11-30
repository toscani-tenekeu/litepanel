<script setup lang="ts">
import Icon from './Icon.vue'
const props = defineProps<{ title: string; wide?: boolean }>()
const emit = defineEmits<{ close: [] }>()
</script>

<template>
  <div class="overlay" @mousedown.self="emit('close')" @keydown.esc="emit('close')">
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
