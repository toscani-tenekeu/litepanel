<script setup lang="ts">
// A main view: a rail of key information on the left, the tools on the right.
// On narrow screens the rail goes first, above the tools.
</script>

<template>
  <div class="ov">
    <aside class="ov-rail"><slot name="rail" /></aside>
    <section class="ov-stage"><slot /></section>
  </div>
</template>
