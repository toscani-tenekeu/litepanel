<script setup lang="ts">
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from './components/Icon.vue'
import Logo from './components/Logo.vue'
import FeatureIcon from './components/FeatureIcon.vue'
import { lookFor } from './look'
import { useNav } from './nav'
import { t, lang } from './i18n'
import { brand, brandLogo, customName } from './brand'
import { tasks, work, stopAll, stopTask } from './tasks'
import Modal from './components/Modal.vue'
import { session, get, post, toasts, ask, attempt, loadSession, net, confirmAction, toast } from './api'
import LevelSwitch from './components/LevelSwitch.vue'
import { showSwitch, managerRole, goUser, goManager } from './level'
import { isDark, toggleTheme, autoSidebar, toggleSidebar } from './theme'

const SearchPalette = defineAsyncComponent(() => import('./components/SearchPalette.vue'))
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
// The current page's entry: the same path, or a page under it (/accounts/3), never a
// neighbour that only starts the same way (/account vs /accounts).
const isActive = (to: string) => to !== '/' && (route.path === to.split('?')[0] || route.path.startsWith(to.split('?')[0] + '/'))
const taskPanel = ref(false)
watch(() => tasks.running.length, (n) => { if (!n) taskPanel.value = false })
const since = (t: number) => {
  const s = Math.max(0, Math.round(Date.now() / 1000 - t))
  return s < 60 ? `${s} s` : s < 3600 ? `${Math.floor(s / 60)} min` : `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`
}
async function stopOne(t: any) {
  if (!(await confirmAction('Stop task', `Stop "${t.title}"? What it was running is stopped at once; a half-done job may need to be run again.`, 'Stop'))) return
  try { await stopTask(t.id); toast('Task stopped') } catch (e: any) { toast(e.message, 'error') }
}
// Search anywhere: Ctrl+K (Cmd+K on a Mac), or / outside a text field.
const searching = ref(false)
const mac = /Mac|iPhone|iPad/.test(navigator.platform)
function onKey(e: KeyboardEvent) {
  if (!session.user) return
  const typing = (e.target as HTMLElement)?.closest?.('input, textarea, select, [contenteditable=true], .cm-editor, .xterm')
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); searching.value = !searching.value }
  else if (e.key === '/' && !typing && !searching.value) { e.preventDefault(); searching.value = true }
}
onMounted(() => document.addEventListener('keydown', onKey))
onBeforeUnmount(() => document.removeEventListener('keydown', onKey))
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
const immersive = computed(() => !!route.meta.immersive)
const nav = useNav()

// Breadcrumbs: Home > Section > Page. Every level links except the last; the page is named as its title is.
const crumbs = computed<{ label: string; to?: string }[]>(() => {
  const p = route.path
  if (p === '/') return []
  const home = { label: lang === 'fr' ? 'Accueil' : 'Home', to: '/' }
  const m = p.match(/^\/p\/([^/]+)\/([^/]+)$/)
  const page = m ? session.pages.find((x: any) => x.addon === m[1] && x.id === m[2]) : null
  // A detail page sits under its list (Domains > lptest.kmerhosting.com).
  const d = p.match(/^\/(domains|accounts|addons)\/(.+)$/)
  if (d) {
    const list = ({ domains: 'Domains', accounts: 'Accounts', addons: 'Addons' } as Record<string, string>)[d[1]]
    return [home, { label: t(list), to: `/${d[1]}` }, { label: decodeURIComponent(d[2]) }]
  }
  for (const g of nav.value) {
    const i = g.items.find((x) => x.to === p)
    if (!i) continue
    const out: { label: string; to?: string }[] = [home]
    if (g.title && g.title !== i.label && g.items[0].to !== p) out.push({ label: t(g.title), to: g.items[0].to })
    out.push({ label: t(i.label) })
    return out
  }
  const label = page?.label || (p.startsWith('/p/') ? decodeURIComponent(p.split('/')[3] || '') : p.slice(1).replace(/^./, (c) => c.toUpperCase()))
  return [home, { label: t(label) }]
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
  <div v-else class="shell" :class="{ auto: autoSidebar, immersive }">
    <div v-if="session.impersonator && !session.switched" class="banner">
      <span>{{ $t('You are signed in as') }} <b>{{ session.user.username }}</b> {{ $t('({0} is acting).', [session.impersonator.username]) }}</span>
      <button class="btn sm" @click="back">{{ $t('Back to {0}', [session.impersonator.username]) }}</button>
    </div>
    <div class="loadbar" :class="{ on: busy }" />
    <header class="head">
      <button v-if="!immersive" class="head-btn menu-btn" @click="toggleMenu" :aria-label="$t('Menu')" :title="$t('Show or hide the menu')"><Icon :name="open ? 'x' : 'panel'" :size="20" /></button>
      <!-- The main views have no sidebar: their tiles are the menu. The brand leads home. -->
      <template v-else>
        <router-link to="/" class="brand"><img v-if="brandLogo" :src="brandLogo" :alt="brand.name || 'litePanel'" class="brand-logo" /><template v-else-if="customName"><Logo :size="26" /><span>{{ brand.name }}</span></template><template v-else><Logo variant="full" :size="26" class="logo-full" /><Logo :size="26" class="logo-mark" /></template></router-link>
      </template>
      <button class="head-search" data-no-busy :aria-label="$t('Search')" @click="searching = true">
        <Icon name="search" :size="16" /><span>{{ $t('Search…') }}</span><kbd>{{ mac ? '⌘' : 'Ctrl' }} K</kbd>
      </button>
      <div class="spacer" />
      <button v-if="immersive && tasks.running.length" class="head-btn head-tasks" :title="$t('See and stop running tasks')" @click="taskPanel = !taskPanel">
        <Icon name="list" :size="18" /><span class="nav-count">{{ tasks.running.length }}</span>
      </button>
      <div v-if="session.user?.role === 'user' && domains.length" class="menu-wrap">
        <button class="domain-btn" :aria-expanded="domMenu" @click="domMenu = !domMenu">
          <Icon name="globe" :size="16" /><span>{{ currentDomain || $t('Domains') }}</span><Icon name="chevron" :size="14" class="chev" />
        </button>
        <div v-if="domMenu" class="menu domain-menu" role="menu">
          <router-link v-for="d in domains" :key="d" :to="`/domains/${d}`" :class="{ on: d === currentDomain }"><Icon name="globe" :size="15" />{{ d }}</router-link>
        </div>
      </div>
      <LevelSwitch v-if="showSwitch" />
      <!-- Source code: for the admin of an unbranded panel only, never for a host's customers. -->
      <a v-if="session.user?.role === 'admin' && !customName && !brandLogo" class="head-btn" href="https://github.com/toscani-tenekeu/litepanel"
        target="_blank" rel="noopener noreferrer" :title="$t('Source code on GitHub')" :aria-label="$t('Source code on GitHub')">
        <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 .5a11.5 11.5 0 0 0-3.64 22.41c.58.1.79-.25.79-.56v-2c-3.2.7-3.88-1.37-3.88-1.37-.53-1.33-1.28-1.69-1.28-1.69-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.71 1.26 3.37.96.1-.75.4-1.26.73-1.55-2.55-.29-5.24-1.28-5.24-5.69 0-1.26.45-2.29 1.19-3.09-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.77 0c2.2-1.49 3.17-1.18 3.17-1.18.63 1.59.23 2.76.11 3.05.74.8 1.19 1.83 1.19 3.09 0 4.42-2.69 5.39-5.26 5.68.41.36.78 1.06.78 2.14v3.17c0 .31.21.67.8.56A11.5 11.5 0 0 0 12 .5z"/></svg>
      </a>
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
          <router-link to="/account"><Icon name="user" />{{ $t('My account') }}</router-link>
          <router-link to="/security"><Icon name="lock" />{{ $t('Security') }}</router-link>
          <router-link to="/audit"><Icon name="history" />{{ $t('Activity') }}</router-link>
          <a v-if="brand.help_url" :href="brand.help_url" target="_blank" rel="noopener"><Icon name="chevron" />{{ $t('Help') }}</a>
          <button v-if="showSwitch" @click="session.switched ? goManager(router) : goUser(router)"><Icon name="user" />{{ session.switched ? $t(managerRole === 'reseller' ? 'Back to reseller level' : 'Back to admin level') : $t('Switch to user level') }}</button>
          <button @click="logout"><Icon name="logout" />{{ $t('Sign out') }}</button>
        </div>
      </div>
    </header>
    <div v-if="open" class="scrim" @click="open = false" />
    <div v-if="taskPanel && (tasks.running.length || work.slow)" class="task-panel" role="dialog" :aria-label="$t('Running tasks')">
      <div class="spread"><b>{{ $t('Running now') }}</b><button class="btn sm ghost icon" :aria-label="$t('Close')" @click="taskPanel = false"><Icon name="x" :size="15" /></button></div>
      <div v-for="t in tasks.running" :key="t.id" class="task-row">
        <span class="spin" />
        <div class="grow"><div class="task-title">{{ t.title }}</div><div class="muted small">{{ since(t.created_at) }}<template v-if="session.user?.role === 'admin' && t.created_by !== session.user?.username"> · {{ t.created_by }}</template></div></div>
        <button class="btn sm danger" @click="stopOne(t)"><Icon name="stop" :size="14" />{{ $t('Stop') }}</button>
      </div>
      <router-link to="/tasks" class="small" @click="taskPanel = false">{{ $t('All tasks') }}</router-link>
    </div>
    <div v-if="net.orphan && !work.slow" class="working-bar" role="status"><span class="spin" />{{ $t('Working…') }}</div>
    <div v-if="work.slow" class="working-bar" role="status">
      <span class="spin" />{{ $t('Working…') }}
      <button class="btn sm danger" @click="stopAll"><Icon name="stop" :size="14" />{{ $t('Stop') }}</button>
    </div>
    <aside v-if="!immersive" class="side" :class="{ open }">
      <nav class="nav">
        <template v-for="grp in nav" :key="grp.title">
          <div v-if="grp.title" class="group">{{ $t(grp.title) }}</div>
          <router-link v-for="i in grp.items" :key="i.to" :to="i.to" :title="$t(i.label)"
            :class="{ active: isActive(i.to) }">
            <FeatureIcon :look="lookFor((i as any).key || i.to, i.icon, (i as any).logo)" :size="14" bare /><span>{{ $t(i.label) }}</span>
            <button v-if="i.to === '/tasks' && tasks.running.length" class="nav-count" :title="$t('See and stop running tasks')" @click.prevent.stop="taskPanel = !taskPanel">{{ tasks.running.length }}</button>
          </router-link>
        </template>
      </nav>
      <router-link to="/" class="side-brand" :title="brand.name || 'litePanel'"><img v-if="brandLogo" :src="brandLogo" :alt="brand.name || 'litePanel'" class="brand-logo" /><template v-else-if="customName"><Logo :size="24" /><span>{{ brand.name }}</span></template><template v-else><Logo variant="full" :size="24" class="logo-full" /><Logo :size="24" class="logo-mark" /></template></router-link>
    </aside>
    <div class="main">
      <div class="content" :class="{ waiting: !ready }">
        <nav v-if="crumbs.length" class="crumbs" :aria-label="$t('Breadcrumb')"><template v-for="(c, n) in crumbs" :key="n"><Icon v-if="n" name="chevron" :size="12" class="crumb-sep" /><router-link v-if="c.to" :to="c.to" class="crumb-link">{{ c.label }}</router-link><span v-else class="crumb-here" aria-current="page">{{ c.label }}</span></template></nav>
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

  <SearchPalette v-if="searching && session.user" @close="searching = false" />
  <Modal v-if="ask.open" :title="ask.title" @close="answer(false)">
    <p class="m0">{{ ask.text }}</p>
    <template #foot>
      <button class="btn" @click="answer(false)">{{ $t('Cancel') }}</button>
      <button class="btn" :class="ask.danger ? 'danger solid' : 'primary'" @click="answer(true)">{{ ask.action }}</button>
    </template>
  </Modal>
  <div class="toasts">
    <div v-for="t in toasts" :key="t.id" class="toast" :class="t.kind">{{ t.text }}</div>
  </div>
</template>
