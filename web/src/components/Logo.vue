<script setup lang="ts">
// The litePanel logo (source files in docs/brand). Flat, hand-drawn paths, no font needed.
// variant "full": the mark and the name "litePanel"; "mark": the mark alone.
// size: the height in px. tone "white": for the blue sign-in panel (white mark, white name).
// plain: the glyph alone, for a blue background.
const props = withDefaults(defineProps<{ variant?: 'full' | 'mark'; size?: number; plain?: boolean; tone?: 'auto' | 'white' }>(), {
  variant: 'mark',
  size: 28,
  tone: 'auto',
})
const full = props.variant === 'full'
const w = full ? 149 : 32
const white = props.tone === 'white'
const tile = white ? 'var(--white)' : 'var(--brand)'
const glyph = white ? 'var(--side)' : 'var(--on-brand)'
const text = white ? 'var(--side-text)' : 'var(--text)'
</script>

<template>
  <svg :width="(props.size * w) / 32" :height="props.size" :viewBox="`0 0 ${w} 32`" class="logo" role="img" aria-label="litePanel">
    <path v-if="!props.plain" :style="{ fill: tile }" d="M7 0h18a7 7 0 0 1 7 7v18a7 7 0 0 1-7 7H7a7 7 0 0 1-7-7V7a7 7 0 0 1 7-7z" />
    <path :style="{ fill: props.plain ? 'var(--white)' : glyph }" d="M8 6h4v20H8zM15 6h9v6h-9zM15 14h9v6h-9zM17 22a2 2 0 1 1 0 4a2 2 0 0 1 0-4z" />
    <g v-if="full" :style="{ color: text }">
      <path fill="none" stroke="currentColor" stroke-width="2.2" d="M46.1 5V25M52 12V25M57.9 8.5V25M55.3 13.1H61.6M65.3 18.5H76.1A5.4 5.4 0 1 0 74.71 22.11" />
      <circle cx="52" cy="8.4" r="1.36" fill="currentColor" />
      <path fill="none" stroke="currentColor" stroke-width="3.5" d="M83.55 6V25M83.55 7.75H87.15A4.25 4.25 0 0 1 87.15 16.25H83.55M98.1 18.5A4.75 4.75 0 1 1 107.6 18.5A4.75 4.75 0 1 1 98.1 18.5ZM107.6 12V25M114.3 25V17.85A4.1 4.1 0 0 1 122.5 17.85V25M114.3 12V25M129.2 18.5H138.7A4.75 4.75 0 1 0 137.48 21.68M145.4 5V25" />
    </g>
  </svg>
</template>
