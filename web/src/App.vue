<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from './components/Icon.vue'
import Logo from './components/Logo.vue'
import FeatureIcon from './components/FeatureIcon.vue'
import { lookFor } from './look'
import { brand } from './brand'
import { tasks, work, stopAll } from './tasks'
import Modal from './components/Modal.vue'
import { session, get, post, toasts, ask, attempt, loadSession, net } from './api'
import { isDark, toggleTheme, autoSidebar, toggleSidebar } from './theme'

const route = useRoute()
const router = useRouter()
const open = ref(false)
const menu = ref(false)
// Hosting accounts: a domain picker in the header, like DirectAdmin's.
const domains = ref<string[]>([])
async function loadDomains() {
  if (session.user?.role !== 'user') return
  try {
    const d = await get('/domains')
    domains.value = (Array.isArray(d) ? d : []).filter((x: any) => x.kind !== 'alias').map((x: any) => x.name).sort()
  } catch {}
}
watch(() => session.user?.id, loadDomains, { immediate: true })
const currentDomain = computed(() => (route.path.startsWith('/domains/') ? decodeURIComponent(route.path.slice(9)) : ''))
// Panel features and tools from installed addons this account may use.
const has = (t: string) => !!session.file_tools?.includes(t)
const domMenu = ref(false)
function closeDomMenu(e: MouseEvent) {
  if (!(e.target as HTMLElement).closest('.menu-wrap')) domMenu.value = false
}
watch(domMenu, (v) => (v ? document.addEventListener('click', closeDomMenu) : document.removeEventListener('click', closeDomMenu)))

// A new page shows a skeleton until its first data has arrived (only if that takes a moment),
// then its blocks rise in. A thin bar at the top shows any request in progress.
const ready = ref(true)
const skeleton = ref(false)
let skelTimer: number | undefined
let doneTimer: number | undefined
function settle() {
  clearTimeout(skelTimer); clearTimeout(doneTimer)
  ready.value = true
  skeleton.value = false
}
watch(() => route.path, async () => {
  if (route.meta.public || !session.user) return
  ready.value = false
  clearTimeout(skelTimer); clearTimeout(doneTimer)
  skelTimer = window.setTimeout(() => { if (!ready.value) skeleton.value = true }, 120)
  doneTimer = window.setTimeout(settle, 8000)
  await nextTick(); await nextTick()
  if (net.pending === 0) settle()
}, { immediate: true })
watch(() => net.pending, (n) => {
  if (n === 0 && !ready.value) settle()
})
const busy = ref(false)
let busyTimer: number | undefined
watch(() => net.pending > 0, (on) => {
  clearTimeout(busyTimer)
  if (on) busyTimer = window.setTimeout(() => (busy.value = true), 200)
  else busy.value = false
})
// The menu button: on phones it slides the sidebar in; on wide screens it collapses it to a rail.
function toggleMenu() {
  if (matchMedia('(max-width: 1055px)').matches) open.value = !open.value
  else toggleSidebar()
}
watch(() => route.fullPath, () => { open.value = false; menu.value = false; domMenu.value = false })
const initials = computed(() => (session.user?.username || '?').slice(0, 2).toUpperCase())
function closeMenu(e: MouseEvent) {
  if (!(e.target as HTMLElement).closest('.menu-wrap')) menu.value = false
}
watch(menu, (v) => (v ? document.addEventListener('click', closeMenu) : document.removeEventListener('click', closeMenu)))

const role = computed(() => session.user?.role)
const nav = computed(() => {
  const r = role.value
  const g: { title: string; items: { to: string; label: string; icon: string; key?: string; logo?: string }[] }[] = [
    { title: '', items: [{ to: '/', label: 'Dashboard', icon: 'dashboard' }] },
  ]
  if (r === 'admin' || r === 'reseller') {
    g.push({ title: 'Accounts', items: [
      { to: '/accounts', label: 'Accounts', icon: 'users' },
      { to: '/packages', label: 'Packages', icon: 'package' },
      { to: '/domains', label: 'Domains', icon: 'globe' },
    ] })
  } else {
    // An account's pages, grouped by what they are about (the addon's category).
    const page = (p: any) => ({ to: `/p/${p.addon}/${p.id}`, label: p.label, icon: p.icon || 'puzzle', key: `${p.addon}/${p.id}`, logo: p.logo })
    const userPages = session.pages.filter((p: any) => p.scope !== 'admin')
    const of = (...cats: string[]) => userPages.filter((p: any) => cats.includes(p.category)).map(page)
    const known = ['Web', 'Mail', 'Databases', 'Files', 'Security', 'Containers', 'Monitoring']
    const groups: [string, { to: string; label: string; icon: string; key?: string; logo?: string }[]][] = [
      ['Websites', [
        { to: '/domains', label: 'Domains', icon: 'globe' },
        ...(session.user?.system_user ? [...(session.features_off?.includes('files') ? [] : [{ to: '/files', label: 'Files', icon: 'folder' }]), ...(has('panel:terminal') ? [{ to: '/terminal', label: 'Terminal', icon: 'terminal' }] : [])] : []),
        ...of('Web'),
      ]],
      ['Email', of('Mail')],
      ['Databases', of('Databases')],
      ['Files and backups', of('Files')],
      ['Security', of('Security', 'Monitoring')],
      ['Servers', of('Containers')],
      ['More', userPages.filter((p: any) => !known.includes(p.category)).map(page)],
    ]
    for (const [title, items] of groups) if (items.length) g.push({ title, items })
  }
  if (r === 'admin') {
    g.push({ title: 'Server', items: [
      ...(has('panel:services') ? [{ to: '/services', label: 'Services', icon: 'services' }] : []),
      { to: '/addons', label: 'Addons', icon: 'puzzle' },
      ...session.pages.filter((p: any) => p.scope === 'admin').map((p: any) => ({ to: `/p/${p.addon}/${p.id}`, label: p.label, icon: p.icon || 'puzzle', key: `${p.addon}/${p.id}`, logo: p.logo })),
      ...(has('panel:firewall') ? [{ to: '/firewall', label: 'Firewall', icon: 'shield' }] : []),
      { to: '/updates', label: 'Updates', icon: 'download' },
      ...(has('panel:terminal') ? [{ to: '/terminal', label: 'Terminal', icon: 'terminal' }] : []),
      { to: '/tasks', label: 'Tasks', icon: 'list' },
      { to: '/settings', label: 'Settings', icon: 'sliders' },
    ] })
  }
  g.push({ title: 'Account', items: [
    { to: '/account', label: 'My account', icon: 'user' },
    { to: '/security', label: 'Security', icon: 'lock' },
    ...(r === 'admin' || r === 'reseller' ? [{ to: '/branding', label: 'Branding', icon: 'sliders' }] : []),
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
    <div class="loadbar" :class="{ on: busy }" />
    <header class="head">
      <button class="head-btn menu-btn" @click="toggleMenu" :aria-label="$t('Menu')" :title="$t('Show or hide the menu')"><Icon :name="open ? 'x' : 'panel'" :size="20" /></button>
      <div class="spacer" />
      <div v-if="session.user?.role === 'user' && domains.length" class="menu-wrap">
        <button class="domain-btn" :aria-expanded="domMenu" @click="domMenu = !domMenu">
          <Icon name="globe" :size="16" /><span>{{ currentDomain || $t('Domains') }}</span><Icon name="chevron" :size="14" class="chev" />
        </button>
        <div v-if="domMenu" class="menu domain-menu" role="menu">
          <router-link v-for="d in domains" :key="d" :to="`/domains/${d}`" :class="{ on: d === currentDomain }"><Icon name="globe" :size="15" />{{ d }}</router-link>
        </div>
      </div>
      <button class="head-btn" @click="toggleTheme" :title="$t(isDark ? 'Light mode' : 'Dark mode')" :aria-label="$t(isDark ? 'Light mode' : 'Dark mode')">
        <Icon :name="isDark ? 'sun' : 'moon'" :size="20" />
      </button>
      <router-link v-if="tasks.running.length" to="/tasks" class="running-chip" :title="tasks.running.map((t) => t.title).join('\n')">
        <span class="spin" />{{ $t('{0} running', [tasks.running.length]) }}
      </router-link>
      <div class="menu-wrap">
        <button class="avatar" :aria-expanded="menu" :aria-label="$t('Account')" @click="menu = !menu">{{ initials }}</button>
        <div v-if="menu" class="menu" role="menu">
          <div class="who">
            <b>{{ session.user.username }}</b>
            <div class="muted small">{{ $t(session.user.role) }} · {{ session.hostname }}</div>
          </div>
          <router-link to="/account"><Icon name="user" />{{ $t('My account') }}</router-link>
          <router-link to="/security"><Icon name="lock" />{{ $t('Security') }}</router-link>
          <router-link to="/audit"><Icon name="history" />{{ $t('Activity') }}</router-link>
          <a v-if="brand.help_url" :href="brand.help_url" target="_blank" rel="noopener"><Icon name="arrow" />{{ $t('Help') }}</a>
          <button @click="logout"><Icon name="logout" />{{ $t('Sign out') }}</button>
        </div>
      </div>
    </header>
    <div v-if="open" class="scrim" @click="open = false" />
    <div v-if="work.slow" class="working-bar" role="status">
      <span class="spin" />{{ $t('Working…') }}
      <button class="btn sm danger" @click="stopAll"><Icon name="stop" :size="14" />{{ $t('Stop') }}</button>
    </div>
    <aside class="side" :class="{ open }">
      <nav class="nav">
        <template v-for="grp in nav" :key="grp.title">
          <div v-if="grp.title" class="group">{{ $t(grp.title) }}</div>
          <router-link v-for="i in grp.items" :key="i.to" :to="i.to" :title="$t(i.label)"
            :class="{ active: i.to !== '/' && route.path.startsWith(i.to) }">
            <FeatureIcon :look="lookFor((i as any).key || i.to, i.icon, (i as any).logo)" :size="14" tile /><span>{{ $t(i.label) }}</span>
          </router-link>
        </template>
      </nav>
      <router-link to="/" class="side-brand" :title="brand.name || 'litePanel'"><img v-if="brand.logo" :src="brand.logo" alt="" class="brand-logo" /><Logo v-else plain :size="24" /><span>{{ brand.name || $t('litePanel') }}</span></router-link>
    </aside>
    <div class="main">
      <div class="content" :class="{ waiting: !ready }">
        <div v-if="skeleton" class="skel-page" aria-busy="true" :aria-label="$t('Loading')">
          <div class="skel skel-title" /><div class="skel skel-line" />
          <div class="grid g4"><div v-for="n in 4" :key="n" class="skel skel-tile" /></div>
          <div class="skel-panel">
            <div class="skel skel-head" />
            <div v-for="n in 5" :key="n" class="skel-row"><div class="skel" /><div class="skel" /><div class="skel" /><div class="skel" /></div>
          </div>
        </div>
        <router-view :key="route.path" />
      </div>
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
