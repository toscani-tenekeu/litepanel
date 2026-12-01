<script setup lang="ts">
// Same mark as the favicon: a blue square with a large, bold white L.
// plain: the white L alone, for the blue sidebar.
const props = defineProps<{ size?: number; plain?: boolean }>()
</script>

<template>
  <svg :width="props.size ?? 28" :height="props.size ?? 28" viewBox="0 0 32 32" aria-hidden="true">
    <rect v-if="!props.plain" width="32" height="32" fill="#0f62fe" />
    <path d="M8 4.5h6v17h11v6H8z" fill="#fff" />
  </svg>
</template>
