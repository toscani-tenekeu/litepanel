<script setup lang="ts">
import { ref, watch } from 'vue'
import { session, get, post, attempt, loadSession } from '../api'
import { useRouter } from 'vue-router'
import Modal from './Modal.vue'
import { creating, managerRole, goUser, goManager } from '../level'

const router = useRouter()
const packages = ref<any[]>([])
const username = ref('')
const packageId = ref<number | null>(null)
const busy = ref(false)

watch(creating, async (on) => {
  if (!on) return
  username.value = session.switched ? '' : (session.user?.username || '')
  try {
    const all = await get('/packages')
    packages.value = (Array.isArray(all) ? all : []).filter((p: any) => p.kind === 'user')
    packageId.value = packages.value[0]?.id ?? null
  } catch {}
})

async function create() {
  busy.value = true
  const ok = await attempt(async () => {
    await post('/auth/personal', { username: username.value.trim(), package_id: packageId.value })
    await post('/auth/switch')
  })
  busy.value = false
  if (!ok) return
  creating.value = false
  await loadSession()
  router.push('/')
}
</script>

<template>
  <div class="level-switch" role="group" :aria-label="$t('Level')">
    <button :class="{ on: !session.switched }" :aria-pressed="!session.switched" @click="goManager(router)">{{ $t(managerRole === 'reseller' ? 'Reseller' : 'Admin') }}</button>
    <button :class="{ on: session.switched }" :aria-pressed="session.switched" @click="goUser(router)">{{ $t('User') }}</button>
  </div>
  <Modal v-if="creating" title="Create your personal account" @close="creating = false">
    <form id="personal-form" @submit.prevent="create">
      <p class="m0">{{ $t('It holds your own websites, email and files.') }}</p>
      <label class="field"><span>{{ $t('Username') }}</span><input v-model="username" required pattern="[a-z][a-z0-9]{2,15}" autocomplete="off" /></label>
      <label class="field"><span>{{ $t('Package') }}</span>
        <select v-model="packageId" required><option v-for="p in packages" :key="p.id" :value="p.id">{{ p.name }}</option></select>
      </label>
    </form>
    <template #foot>
      <button class="btn" type="button" @click="creating = false">{{ $t('Cancel') }}</button>
      <button class="btn primary" type="submit" form="personal-form" :disabled="busy || !packageId">{{ $t('Create') }}</button>
    </template>
  </Modal>
</template>
