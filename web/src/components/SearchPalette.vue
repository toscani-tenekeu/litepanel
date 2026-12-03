<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import Icon from './Icon.vue'
import FeatureIcon from './FeatureIcon.vue'
import { lookFor } from '../look'
import { navGroups } from '../nav'
import { session, get } from '../api'
import { t } from '../i18n'
import { toggleTheme } from '../theme'

// Search anything in the panel (Ctrl+K or /): pages, domains, accounts, packages and
// quick actions, grouped, with the keyboard only.
const emit = defineEmits<{ close: [] }>()
const router = useRouter()
const q = ref('')
const sel = ref(0)
const input = ref<HTMLInputElement>()
const list = ref<HTMLElement>()

interface Hit { group: string; label: string; hint?: string; to?: string; run?: () => void; icon: string; look?: any; score: number }
const domains = ref<any[]>([])
const accounts = ref<any[]>([])
const packages = ref<any[]>([])
// The last five domains and accounts opened from here, shown first when the box is empty.
const RECENT = 'lp-recent'
const recent = (): Omit<Hit, 'score'>[] => { try { return JSON.parse(localStorage.getItem(RECENT) || '[]') } catch { return [] } }
const manager = computed(() => session.user?.role !== 'user')

onMounted(async () => {
  input.value?.focus()
  const quiet = (p: Promise<any>) => p.catch(() => [])
  const [d, a, p] = await Promise.all([quiet(get('/domains')), manager.value ? quiet(get('/accounts')) : [], manager.value ? quiet(get('/packages')) : []])
  domains.value = d || []; accounts.value = a || []; packages.value = p || []
})

// Letters in order, closer and earlier is better; 0 means no match.
function score(text: string, needle: string): number {
  if (!needle) return 1
  const s = text.toLowerCase(), n = needle.toLowerCase()
  const at = s.indexOf(n)
  if (at >= 0) return 100 - Math.min(at, 50) + (at === 0 ? 50 : 0)
  let i = 0, last = -1, gaps = 0
  for (const c of n) {
    const j = s.indexOf(c, last + 1)
    if (j < 0) return 0
    if (last >= 0) gaps += j - last - 1
    last = j; i++
  }
  return Math.max(1, 40 - gaps)
}

const actions = computed<Omit<Hit, 'score'>[]>(() => [
  ...(manager.value ? [{ group: 'Actions', label: t('New account'), to: '/accounts?new=1', icon: 'plus' }] : []),
  { group: 'Actions', label: t('Add domain'), to: '/domains?new=1', icon: 'plus' },
  { group: 'Actions', label: t('Switch light or dark mode'), run: toggleTheme, icon: 'moon' },
  { group: 'Actions', label: t('Running tasks'), to: '/tasks', icon: 'list' },
])

const hits = computed<Hit[]>(() => {
  const n = q.value.trim()
  const out: Hit[] = []
  const add = (h: Omit<Hit, 'score'>, ...texts: string[]) => {
    const s = Math.max(...texts.map((x) => score(x, n)))
    if (s) out.push({ ...h, score: s })
  }
  for (const g of navGroups.value)
    for (const i of g.items) add({ group: 'Pages', label: t(i.label), hint: g.title ? t(g.title) : '', to: i.to, icon: i.icon, look: lookFor(i.key || i.to, i.icon, i.logo) }, t(i.label), i.label)
  for (const d of domains.value) add({ group: 'Domains', label: d.name, hint: manager.value ? d.owner : t(d.kind), to: `/domains/${d.name}`, icon: 'globe' }, d.name)
  for (const a of accounts.value) add({ group: 'Accounts', label: a.username, hint: [t(a.role), a.email].filter(Boolean).join(' · '), to: `/accounts/${a.id}`, icon: 'user' }, a.username, a.email || '')
  for (const p of packages.value) add({ group: 'Packages', label: p.name, hint: t(p.kind === 'reseller' ? 'Reseller package' : 'User package'), to: '/packages', icon: 'package' }, p.name)
  for (const a of actions.value) add(a, a.label)
  // Without a query: pages and actions only, in menu order.
  const rec = n ? [] : recent().filter((r) => r.to && (r.to.startsWith('/domains/') ? domains.value.some((d) => `/domains/${d.name}` === r.to) : accounts.value.some((a) => `/accounts/${a.id}` === r.to))).map((r) => ({ ...r, group: 'Recent', score: 1 }))
  const shown = n ? out.sort((a, b) => b.score - a.score) : [...rec, ...out.filter((h) => h.group === 'Pages' || h.group === 'Actions')]
  const order = ['Recent', 'Pages', 'Domains', 'Accounts', 'Packages', 'Actions']
  const top = n ? shown.slice(0, 40) : shown
  // Keep the best group first, then the usual order.
  const best = top[0]?.group
  return top.sort((a, b) => (a.group === b.group ? 0 : a.group === best ? -1 : b.group === best ? 1 : order.indexOf(a.group) - order.indexOf(b.group)))
})
const grouped = computed(() => {
  const g: { name: string; items: { h: Hit; i: number }[] }[] = []
  hits.value.forEach((h, i) => {
    let last = g[g.length - 1]
    if (!last || last.name !== h.group) g.push((last = { name: h.group, items: [] }))
    last.items.push({ h, i })
  })
  return g
})
watch(q, () => (sel.value = 0))

function go(h?: Hit) {
  if (!h) return
  emit('close')
  if (h.group === 'Domains' || h.group === 'Accounts' || h.group === 'Recent') {
    const { score: _s, run: _r, look: _l, ...keep } = h as any
    try { localStorage.setItem(RECENT, JSON.stringify([keep, ...recent().filter((r) => r.to !== h.to)].slice(0, 5))) } catch {}
  }
  if (h.run) h.run()
  else if (h.to) router.push(h.to)
}
function move(d: number) {
  const n = hits.value.length
  if (!n) return
  sel.value = (sel.value + d + n) % n
  nextTick(() => list.value?.querySelector('.sp-item.on')?.scrollIntoView({ block: 'nearest' }))
}
</script>

<template>
  <div class="sp-scrim" @mousedown.self="emit('close')">
    <div class="sp" role="dialog" :aria-label="$t('Search')">
      <div class="sp-input">
        <Icon name="search" :size="18" />
        <input ref="input" v-model="q" :placeholder="$t('Search pages, domains, accounts…')" autocomplete="off" spellcheck="false"
          @keydown.down.prevent="move(1)" @keydown.up.prevent="move(-1)" @keydown.enter.prevent="go(hits[sel])" @keydown.esc.prevent="emit('close')" />
        <kbd>Esc</kbd>
      </div>
      <div ref="list" class="sp-list">
        <section v-for="g in grouped" :key="g.name">
          <div class="sp-group">{{ $t(g.name) }}</div>
          <button v-for="{ h, i } in g.items" :key="g.name + h.label + i" class="sp-item" :class="{ on: i === sel }" @mousemove="sel = i" @click="go(h)">
            <FeatureIcon v-if="h.look" :look="h.look" :size="16" tile />
            <span v-else class="sp-ico"><Icon :name="h.icon" :size="15" /></span>
            <span class="sp-label">{{ h.label }}</span>
            <span v-if="h.hint" class="sp-hint">{{ h.hint }}</span>
            <Icon v-if="i === sel" name="chevron" :size="14" class="sp-go" />
          </button>
        </section>
        <div v-if="!hits.length" class="sp-empty">{{ $t('Nothing found for "{0}".', [q]) }}</div>
      </div>
      <div class="sp-foot"><span><kbd>↑</kbd><kbd>↓</kbd> {{ $t('to move') }}</span><span><kbd>Enter</kbd> {{ $t('to open') }}</span><span><kbd>Ctrl</kbd><kbd>K</kbd> {{ $t('anywhere') }}</span></div>
    </div>
  </div>
</template>
