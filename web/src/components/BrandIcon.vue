<script setup lang="ts">
import { computed } from 'vue'
import { logoFor } from '../logos'
import { isDark } from '../theme'

// A product's own logo in its own colour. Very dark logos use the text colour on dark
// backgrounds so they stay visible.
// onLight: always on a light background (the sidebar's white squares), so the brand colour stays.
const props = defineProps<{ name: string; size?: number; mono?: boolean; onLight?: boolean }>()
const logo = computed(() => logoFor(props.name))
const fill = computed(() => {
  if (!logo.value || props.mono) return 'currentColor'
  const n = parseInt(logo.value.hex, 16)
  const lum = (0.299 * ((n >> 16) & 255) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255
  return isDark.value && !props.onLight && lum < 0.25 ? 'currentColor' : `#${logo.value.hex}`
})
</script>

<template>
  <svg v-if="logo" class="brand-icon" :width="size || 20" :height="size || 20" viewBox="0 0 24 24" role="img" :aria-label="logo.title">
    <path :d="logo.path" :fill="fill" />
  </svg>
</template>
