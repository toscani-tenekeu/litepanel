<script setup lang="ts">
import { computed } from 'vue'
import Icon from './Icon.vue'
import BrandIcon from './BrandIcon.vue'
import { logoFor } from '../logos'
import type { Look } from '../look'

// A feature's icon: its product logo, or its coloured icon. "tile" puts it on a small
// white square (for the blue sidebar), flat: no shadow.
const props = defineProps<{ look: Look; size?: number; tile?: boolean; bare?: boolean }>()
const hasLogo = computed(() => !!logoFor(props.look.logo))
</script>

<template>
  <span class="feature-icon" :class="{ tile }" :style="tile || bare ? { width: `${(size || 16) + 8}px`, height: `${(size || 16) + 8}px` } : {}">
    <BrandIcon v-if="hasLogo" :name="look.logo!" :size="size || 16" :on-light="tile" />
    <Icon v-else :name="look.icon" :size="size || 16" :color="look.color" />
  </span>
</template>
