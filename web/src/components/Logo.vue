<script setup lang="ts">
// Same mark as the favicon: a blue rounded square with a white L.
const props = defineProps<{ size?: number }>()
</script>

<template>
  <svg :width="props.size ?? 28" :height="props.size ?? 28" viewBox="0 0 32 32" aria-hidden="true">
    <rect width="32" height="32" rx="8" fill="#2563eb" />
    <path d="M10 8v16h12" stroke="#fff" stroke-width="3.5" fill="none" stroke-linecap="round" stroke-linejoin="round" />
  </svg>
</template>
