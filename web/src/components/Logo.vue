<script setup lang="ts">
// Same mark as the favicon: a blue square with a large, bold white L.
const props = defineProps<{ size?: number }>()
</script>

<template>
  <svg :width="props.size ?? 28" :height="props.size ?? 28" viewBox="0 0 32 32" aria-hidden="true">
    <rect width="32" height="32" fill="#0f62fe" />
    <path d="M8 4.5h6v17h11v6H8z" fill="#fff" />
  </svg>
</template>
