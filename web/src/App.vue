<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from './components/Icon.vue'
import Logo from './components/Logo.vue'
import Modal from './components/Modal.vue'
import { session, post, toasts, ask, attempt, loadSession } from './api'
import { isDark, toggleTheme, autoSidebar, toggleSidebar } from './theme'

const route = useRoute()
const router = useRouter()
const open = ref(false)
const menu = ref(false)
watch(() => route.fullPath, () => { open.value = false; menu.value = false })
const initials = computed(() => (session.user?.username || '?').slice(0, 2).toUpperCase())
function closeMenu(e: MouseEvent) {
  if (!(e.target as HTMLElement).closest('.menu-wrap')) menu.value = false
}
watch(menu, (v) => (v ? document.addEventListener('click', closeMenu) : document.removeEventListener('click', closeMenu)))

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
  <div v-else class="shell" :class="{ auto: autoSidebar }">
    <div v-if="session.impersonator" class="banner">
      <span>{{ $t('You are signed in as') }} <b>{{ session.user.username }}</b> {{ $t('({0} is acting).', [session.impersonator.username]) }}</span>
      <button class="btn sm" @click="back">{{ $t('Back to {0}', [session.impersonator.username]) }}</button>
    </div>
    <header class="head">
      <button class="head-btn menu-btn" @click="open = !open" :aria-label="$t('Menu')"><Icon :name="open ? 'x' : 'menu'" :size="20" /></button>
      <router-link to="/" class="brand"><Logo :size="26" /><span>{{ $t('litePanel') }}</span></router-link>
      <div class="spacer" />
      <button class="head-btn" @click="toggleTheme" :title="$t(isDark ? 'Light mode' : 'Dark mode')" :aria-label="$t(isDark ? 'Light mode' : 'Dark mode')">
        <Icon :name="isDark ? 'sun' : 'moon'" :size="20" />
      </button>
      <div class="menu-wrap">
        <button class="avatar" :aria-expanded="menu" :aria-label="$t('Account')" @click="menu = !menu">{{ initials }}</button>
        <div v-if="menu" class="menu" role="menu">
          <div class="who">
            <b>{{ session.user.username }}</b>
            <div class="muted small">{{ $t(session.user.role) }} · {{ session.hostname }}</div>
          </div>
          <router-link to="/security"><Icon name="lock" />{{ $t('Security') }}</router-link>
          <router-link to="/audit"><Icon name="history" />{{ $t('Activity') }}</router-link>
          <button @click="logout"><Icon name="logout" />{{ $t('Sign out') }}</button>
        </div>
      </div>
    </header>
    <div v-if="open" class="scrim" @click="open = false" />
    <aside class="side" :class="{ open }">
      <nav class="nav">
        <template v-for="grp in nav" :key="grp.title">
          <div v-if="grp.title" class="group">{{ $t(grp.title) }}</div>
          <router-link v-for="i in grp.items" :key="i.to" :to="i.to" :title="$t(i.label)"
            :class="{ active: i.to !== '/' && route.path.startsWith(i.to) }">
            <Icon :name="i.icon" :size="16" /><span>{{ $t(i.label) }}</span>
          </router-link>
        </template>
      </nav>
      <div class="side-foot">
        <button class="pin" @click="toggleSidebar" :aria-pressed="!autoSidebar">
          <span>{{ $t(autoSidebar ? 'Keep sidebar open' : 'Use automatic sidebar') }}</span>
          <Icon :name="autoSidebar ? 'pin' : 'unpin'" :size="16" />
        </button>
      </div>
    </aside>
    <div class="main">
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
