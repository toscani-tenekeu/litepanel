<script setup lang="ts">
import { computed } from 'vue'
const props = defineProps<{ used: number; total: number }>()
const pct = computed(() => (props.total > 0 ? Math.min(100, (props.used / props.total) * 100) : 0))
</script>

<template>
  <div class="meter" :class="{ hot: pct >= 75 && pct < 90, full: pct >= 90 }"><i :style="{ width: pct + '%' }" /></div>
</template>
