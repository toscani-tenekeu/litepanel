<script setup lang="ts">
import { computed } from 'vue'
import { lang } from '../i18n'

// Ticked = the account (or package) gets it. Features off above (the package, the
// reseller, the person creating it) are shown off and can't be ticked.
const props = defineProps<{ features: any[]; locked?: string[]; modelValue: string[] }>()
const emit = defineEmits<{ 'update:modelValue': [string[]] }>()
const locked = computed(() => new Set(props.locked || []))

function toggle(id: string, on: boolean) {
  const off = new Set(props.modelValue)
  on ? off.delete(id) : off.add(id)
  emit('update:modelValue', [...off].sort())
}
const label = (f: any) => f.translations?.[lang]?.[f.name] || f.name
</script>

<template>
  <div class="checks">
    <label v-for="f in features" :key="f.id" class="check" :title="locked.has(f.id) ? $t('Not available from above') : ''">
      <input
        type="checkbox"
        :checked="!locked.has(f.id) && !modelValue.includes(f.id)"
        :disabled="locked.has(f.id)"
        @change="toggle(f.id, ($event.target as HTMLInputElement).checked)"
      />
      {{ $t(label(f)) }}
    </label>
  </div>
</template>
