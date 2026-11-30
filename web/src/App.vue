<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from './components/Icon.vue'
import Logo from './components/Logo.vue'
import Modal from './components/Modal.vue'
import { session, post, toasts, ask, attempt, loadSession } from './api'

const route = useRoute()
const router = useRouter()
const open = ref(false)
watch(() => route.fullPath, () => (open.value = false))

const role = computed(() => session.user?.role)
const nav = computed(() => {
  const r = role.value
  const g: { title: string; items: { to: string; label: string; icon: string }[] }[] = [
    { title: '', items: [{ to: '/', label: 'Dashboard', icon: 'dashboard' }] },
  ]
  if (r === 'admin' || r === 'reseller') {
    g.push({ title: 'Accounts', items: [
      { to: '/accounts', label: 'Accounts', icon: 'users' },
      { to: '/packages', label: 'Packages', icon: 'package' },
      { to: '/domains', label: 'Domains', icon: 'globe' },
    ] })
  } else {
    g.push({ title: 'Hosting', items: [
      { to: '/domains', label: 'Domains', icon: 'globe' },
      ...(session.user?.system_user ? [{ to: '/files', label: 'Files', icon: 'folder' }] : []),
      ...session.pages.filter((p: any) => p.scope !== 'admin').map((p: any) => ({ to: `/p/${p.addon}/${p.id}`, label: p.label, icon: p.icon || 'puzzle' })),
    ] })
  }
  if (r === 'admin') {
    g.push({ title: 'Server', items: [
      { to: '/services', label: 'Services', icon: 'services' },
      { to: '/addons', label: 'Addons', icon: 'puzzle' },
      ...session.pages.filter((p: any) => p.scope === 'admin').map((p: any) => ({ to: `/p/${p.addon}/${p.id}`, label: p.label, icon: p.icon || 'puzzle' })),
      { to: '/firewall', label: 'Firewall', icon: 'shield' },
      { to: '/updates', label: 'Updates', icon: 'download' },
      { to: '/tasks', label: 'Tasks', icon: 'list' },
      { to: '/settings', label: 'Settings', icon: 'sliders' },
    ] })
  }
  g.push({ title: 'Account', items: [
    { to: '/security', label: 'Security', icon: 'lock' },
    { to: '/audit', label: 'Activity', icon: 'history' },
  ] })
  return g
})

async function logout() {
  await attempt(() => post('/auth/logout'))
  session.user = null
  router.push('/login')
}

async function back() {
  if (await attempt(() => post('/auth/return'))) {
    await loadSession()
    router.push('/accounts')
  }
}

function answer(v: boolean) {
  ask.open = false
  ask.resolve?.(v)
}
</script>

<template>
  <router-view v-if="route.meta.public || !session.user" />
  <div v-else class="shell">
    <div v-if="open" class="scrim" @click="open = false" />
    <aside class="side" :class="{ open }">
      <div class="brand"><Logo />{{ $t('litePanel') }}</div>
      <nav class="nav">
        <template v-for="grp in nav" :key="grp.title">
          <div v-if="grp.title" class="group">{{ $t(grp.title) }}</div>
          <router-link v-for="i in grp.items" :key="i.to" :to="i.to"
            :class="{ active: i.to !== '/' && route.path.startsWith(i.to) }">
            <Icon :name="i.icon" />{{ $t(i.label) }}
          </router-link>
        </template>
      </nav>
      <div class="side-foot spread">
        <div style="min-width: 0">
          <div style="font-weight: 600; overflow: hidden; text-overflow: ellipsis">{{ session.user.username }}</div>
          <div class="muted small">{{ $t(session.user.role) }} · {{ session.hostname }}</div>
        </div>
        <button class="btn ghost icon" :title="$t('Sign out')" @click="logout"><Icon name="logout" /></button>
      </div>
    </aside>
    <div class="main">
      <div class="top">
        <button class="btn ghost icon" @click="open = !open" :aria-label="$t('Menu')"><Icon name="menu" /></button><Logo :size="22" />{{ $t('litePanel') }}
      </div>
      <div v-if="session.impersonator" class="banner">
        <span>{{ $t('You are signed in as') }} <b>{{ session.user.username }}</b> {{ $t('({0} is acting).', [session.impersonator.username]) }}</span>
        <button class="btn sm" @click="back">{{ $t('Back to {0}', [session.impersonator.username]) }}</button>
      </div>
      <div class="content"><router-view :key="route.path" /></div>
    </div>
  </div>

  <Modal v-if="ask.open" :title="ask.title" @close="answer(false)">
    <p style="margin: 0">{{ ask.text }}</p>
    <template #foot>
      <button class="btn" @click="answer(false)">{{ $t('Cancel') }}</button>
      <button class="btn danger solid" @click="answer(true)">{{ ask.action }}</button>
    </template>
  </Modal>
  <div class="toasts">
    <div v-for="t in toasts" :key="t.id" class="toast" :class="t.kind">{{ t.text }}</div>
  </div>
</template>
