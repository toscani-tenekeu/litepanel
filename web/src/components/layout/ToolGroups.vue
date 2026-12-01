<script setup lang="ts">
import FeatureIcon from '../FeatureIcon.vue'
import { lookFor } from '../../look'
import type { NavGroup } from '../../nav'

// The panel's tools in groups, as tiles: a product logo or a coloured icon, the name,
// and a short status when there is one ("3 accounts").
defineProps<{ groups: NavGroup[]; status?: Record<string, string> }>()
</script>

<template>
  <div class="tg">
    <section v-for="g in groups" :key="g.title" class="tg-group">
      <h2 class="tg-title">{{ $t(g.title) }}</h2>
      <div class="tg-grid">
        <router-link v-for="i in g.items" :key="i.to" :to="i.to" class="tg-tile">
          <FeatureIcon :look="lookFor(i.key || i.to, i.icon, i.logo)" :size="28" />
          <span class="tg-label">{{ $t(i.label) }}</span>
          <span v-if="status?.[i.to]" class="tg-status">{{ status[i.to] }}</span>
        </router-link>
      </div>
    </section>
  </div>
</template>
