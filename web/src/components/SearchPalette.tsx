import { createEffect, createMemo, createSignal, For, on, onMount, Show } from 'solid-js'
import { useNavigate } from '@solidjs/router'
import Icon from './Icon'
import FeatureIcon from './FeatureIcon'
import { lookFor } from '../look'
import { navGroups } from '../nav'
import { session, get } from '../api'
import { t } from '../i18n'
import { toggleTheme } from '../theme'

interface Hit { group: string; label: string; hint?: string; to?: string; run?: () => void; icon: string; look?: any; score: number }
// The last five domains and accounts opened from here, shown first when the box is empty.
const RECENT = 'lp-recent'
const recent = (): Omit<Hit, 'score'>[] => { try { return JSON.parse(localStorage.getItem(RECENT) || '[]') } catch { return [] } }

// Letters in order, closer and earlier is better; 0 means no match.
function score(text: string, needle: string): number {
  if (!needle) return 1
  const s = text.toLowerCase(), n = needle.toLowerCase()
  const at = s.indexOf(n)
  if (at >= 0) return 100 - Math.min(at, 50) + (at === 0 ? 50 : 0)
  let last = -1, gaps = 0
  for (const c of n) {
    const j = s.indexOf(c, last + 1)
    if (j < 0) return 0
    if (last >= 0) gaps += j - last - 1
    last = j
  }
  return Math.max(1, 40 - gaps)
}

// Search anything in the panel (Ctrl+K or /): pages, domains, accounts, packages and
// quick actions, grouped, with the keyboard only.
export default function SearchPalette(props: { onClose: () => void }) {
  const navigate = useNavigate()
  const [q, setQ] = createSignal('')
  const [sel, setSel] = createSignal(0)
  const [domains, setDomains] = createSignal<any[]>([])
  const [accounts, setAccounts] = createSignal<any[]>([])
  const [packages, setPackages] = createSignal<any[]>([])
  let input!: HTMLInputElement
  let list!: HTMLDivElement
  const manager = () => session.user?.role !== 'user'

  onMount(async () => {
    input.focus()
    const quiet = (p: Promise<any>) => p.catch(() => [])
    const [d, a, p] = await Promise.all([quiet(get('/domains')), manager() ? quiet(get('/accounts')) : [], manager() ? quiet(get('/packages')) : []])
    setDomains(d || []); setAccounts(a || []); setPackages(p || [])
  })

  const actions = (): Omit<Hit, 'score'>[] => [
    ...(manager() ? [{ group: 'Actions', label: t('New account'), to: '/accounts?new=1', icon: 'plus' }] : []),
    { group: 'Actions', label: t('Add domain'), to: '/domains?new=1', icon: 'plus' },
    { group: 'Actions', label: t('Switch light or dark mode'), run: toggleTheme, icon: 'moon' },
    { group: 'Actions', label: t('Running tasks'), to: '/tasks', icon: 'list' },
  ]

  const hits = createMemo<Hit[]>(() => {
    const n = q().trim()
    const out: Hit[] = []
    const add = (h: Omit<Hit, 'score'>, ...texts: string[]) => {
      const s = Math.max(...texts.map((x) => score(x, n)))
      if (s) out.push({ ...h, score: s })
    }
    for (const g of navGroups())
      for (const i of g.items) add({ group: 'Pages', label: t(i.label), hint: g.title ? t(g.title) : '', to: i.to, icon: i.icon, look: lookFor(i.key || i.to, i.icon, i.logo) }, t(i.label), i.label)
    for (const d of domains()) add({ group: 'Domains', label: d.name, hint: manager() ? d.owner : t(d.kind), to: `/domains/${d.name}`, icon: 'globe' }, d.name)
    for (const a of accounts()) add({ group: 'Accounts', label: a.username, hint: [t(a.role), a.email].filter(Boolean).join(' · '), to: `/accounts/${a.id}`, icon: 'user' }, a.username, a.email || '')
    for (const p of packages()) add({ group: 'Packages', label: p.name, hint: t(p.kind === 'reseller' ? 'Reseller package' : 'User package'), to: '/packages', icon: 'package' }, p.name)
    for (const a of actions()) add(a, a.label)
    // Without a query: pages and actions only, in menu order.
    const rec = n ? [] : recent().filter((r) => r.to && (r.to.startsWith('/domains/') ? domains().some((d) => `/domains/${d.name}` === r.to) : accounts().some((a) => `/accounts/${a.id}` === r.to))).map((r) => ({ ...r, group: 'Recent', score: 1 }))
    const shown = n ? out.sort((a, b) => b.score - a.score) : [...rec, ...out.filter((h) => h.group === 'Pages' || h.group === 'Actions')]
    const order = ['Recent', 'Pages', 'Domains', 'Accounts', 'Packages', 'Actions']
    const top = n ? shown.slice(0, 40) : shown
    // Keep the best group first, then the usual order.
    const best = top[0]?.group
    return top.sort((a, b) => (a.group === b.group ? 0 : a.group === best ? -1 : b.group === best ? 1 : order.indexOf(a.group) - order.indexOf(b.group)))
  })
  const grouped = createMemo(() => {
    const g: { name: string; items: { h: Hit; i: number }[] }[] = []
    hits().forEach((h, i) => {
      let last = g[g.length - 1]
      if (!last || last.name !== h.group) g.push((last = { name: h.group, items: [] }))
      last.items.push({ h, i })
    })
    return g
  })
  createEffect(on(q, () => setSel(0), { defer: true }))

  function go(h?: Hit) {
    if (!h) return
    props.onClose()
    if (h.group === 'Domains' || h.group === 'Accounts' || h.group === 'Recent') {
      const { score: _s, run: _r, look: _l, ...keep } = h as any
      try { localStorage.setItem(RECENT, JSON.stringify([keep, ...recent().filter((r) => r.to !== h.to)].slice(0, 5))) } catch {}
    }
    if (h.run) h.run()
    else if (h.to) navigate(h.to)
  }
  function move(d: number) {
    const n = hits().length
    if (!n) return
    setSel((sel() + d + n) % n)
    queueMicrotask(() => list.querySelector('.sp-item.on')?.scrollIntoView({ block: 'nearest' }))
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') { e.preventDefault(); move(1) }
    else if (e.key === 'ArrowUp') { e.preventDefault(); move(-1) }
    else if (e.key === 'Enter') { e.preventDefault(); go(hits()[sel()]) }
    else if (e.key === 'Escape') { e.preventDefault(); props.onClose() }
  }

  return (
    <div class="sp-scrim" onMouseDown={(e) => e.target === e.currentTarget && props.onClose()}>
      <div class="sp" role="dialog" aria-label={t('Search')}>
        <div class="sp-input">
          <Icon name="search" size={18} />
          <input ref={input} value={q()} onInput={(e) => setQ(e.currentTarget.value)} placeholder={t('Search pages, domains, accounts…')} autocomplete="off" spellcheck={false} onKeyDown={onKey} />
          <kbd>Esc</kbd>
        </div>
        <div ref={list} class="sp-list">
          <For each={grouped()}>
            {(g) => (
              <section>
                <div class="sp-group">{t(g.name)}</div>
                <For each={g.items}>
                  {({ h, i }) => (
                    <button class="sp-item" classList={{ on: i === sel() }} onMouseMove={() => setSel(i)} onClick={() => go(h)}>
                      <Show when={h.look} fallback={<span class="sp-ico"><Icon name={h.icon} size={15} /></span>}>
                        <FeatureIcon look={h.look} size={16} tile />
                      </Show>
                      <span class="sp-label">{h.label}</span>
                      <Show when={h.hint}><span class="sp-hint">{h.hint}</span></Show>
                      <Show when={i === sel()}><Icon name="chevron" size={14} class="sp-go" /></Show>
                    </button>
                  )}
                </For>
              </section>
            )}
          </For>
          <Show when={!hits().length}><div class="sp-empty">{t('Nothing found for "{0}".', [q()])}</div></Show>
        </div>
        <div class="sp-foot"><span><kbd>↑</kbd><kbd>↓</kbd> {t('to move')}</span><span><kbd>Enter</kbd> {t('to open')}</span><span><kbd>Ctrl</kbd><kbd>K</kbd> {t('anywhere')}</span></div>
      </div>
    </div>
  )
}
