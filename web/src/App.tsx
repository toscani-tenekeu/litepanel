import { createEffect, createMemo, createSignal, For, lazy, on, onCleanup, onMount, Show, type JSX } from 'solid-js'
import { useCurrentMatches, useIsRouting, useLocation, useNavigate } from '@solidjs/router'
import Icon from './components/Icon'
import Logo from './components/Logo'
import FeatureIcon from './components/FeatureIcon'
import Modal from './components/Modal'
import LevelSwitch from './components/LevelSwitch'
import { lookFor } from './look'
import { navGroups } from './nav'
import { t, lang } from './i18n'
import { brand, brandLogo, customName } from './brand'
import { tasks, work, stopAll, stopTask } from './tasks'
import { session, get, post, toasts, ask, attempt, loadSession, net, confirmAction, toast } from './api'
import { showSwitch, managerRole, goUser, goManager } from './level'
import { isDark, toggleTheme, autoSidebar, toggleSidebar } from './theme'
import type { RouteInfo } from './main'

const SearchPalette = lazy(() => import('./components/SearchPalette'))
const mac = /Mac|iPhone|iPad/.test(navigator.platform)

// The link that started a navigation shows a spinner while its page loads (a lazy page,
// its first data), so a click never looks ignored.
let navLink: HTMLAnchorElement | null = null
document.addEventListener('click', (e) => {
  const a = (e.target as HTMLElement).closest?.('a[href^="/"]') as HTMLAnchorElement | null
  if (a && !a.target) navLink = a
}, true)

/** The brand at the top of the header or the foot of the sidebar: the account's logo, its name, or litePanel's own. */
function BrandMark(props: { size: number }) {
  return (
    <Show when={brandLogo()} fallback={
      <Show when={customName()} fallback={<><Logo variant="full" size={props.size} class="logo-full" /><Logo size={props.size} class="logo-mark" /></>}>
        <Logo size={props.size} /><span>{brand.name}</span>
      </Show>
    }>
      <img src={brandLogo()} alt={brand.name || 'litePanel'} class="brand-logo" />
    </Show>
  )
}

/** Opens a small menu and closes it on any click outside its .menu-wrap. */
function useMenu() {
  const [open, setOpen] = createSignal(false)
  const close = (e: MouseEvent) => { if (!(e.target as HTMLElement).closest('.menu-wrap')) setOpen(false) }
  createEffect(() => (open() ? document.addEventListener('click', close) : document.removeEventListener('click', close)))
  onCleanup(() => document.removeEventListener('click', close))
  return [open, setOpen] as const
}

export default function App(props: { children?: JSX.Element }) {
  const loc = useLocation()
  const navigate = useNavigate()
  const matches = useCurrentMatches()
  const routing = useIsRouting()
  const info = (): RouteInfo => (matches().at(-1)?.route.info as RouteInfo) || {}

  // Who may see the page: public pages are for signed-out people, the rest need a
  // session and, for some, a role.
  const allowed = createMemo(() => {
    const i = info()
    if (i.public) return !(session.user && loc.pathname === '/login')
    if (!session.user) return false
    return !i.roles || i.roles.includes(session.user.role)
  })
  createEffect(() => {
    if (allowed() || !session.loaded) return
    navigate(info().public || session.user ? '/' : '/login', { replace: true })
  })

  // the spinner on the link being followed
  let navTimer = 0
  createEffect(on(routing, (r) => {
    clearTimeout(navTimer)
    if (r) {
      const el = navLink
      navTimer = window.setTimeout(() => el?.isConnected && el.classList.add('nav-wait'), 120)
    } else {
      navLink?.classList.remove('nav-wait')
      navLink = null
    }
  }))

  function answer(v: boolean) {
    ask.open = false
    ask.resolve?.(v)
  }

  return (
    <>
      <Show when={allowed()}>
        <Show when={!info().public && session.user} fallback={props.children}>
          <Shell immersive={!!info().immersive}>{props.children}</Shell>
        </Show>
      </Show>
      <Show when={ask.open}>
        <Modal
          title={ask.title}
          onClose={() => answer(false)}
          foot={<>
            <button class="btn" onClick={() => answer(false)}>{t('Cancel')}</button>
            <button class={`btn ${ask.danger ? 'danger solid' : 'primary'}`} onClick={() => answer(true)}>{ask.action}</button>
          </>}
        >
          <p class="m0">{ask.text}</p>
        </Modal>
      </Show>
      <div class="toasts">
        <For each={toasts}>{(x) => <div class={`toast ${x.kind}`}>{x.text}</div>}</For>
      </div>
    </>
  )
}

function Shell(props: { immersive: boolean; children?: JSX.Element }) {
  const loc = useLocation()
  const navigate = useNavigate()
  const [open, setOpen] = createSignal(false)
  const [menu, setMenu] = useMenu()
  const [domMenu, setDomMenu] = useMenu()
  const [taskPanel, setTaskPanel] = createSignal(false)
  const [searching, setSearching] = createSignal(false)

  // Hosting accounts: a domain picker in the header.
  const [domains, setDomains] = createSignal<string[]>([])
  createEffect(on(() => session.user?.id, async () => {
    if (session.user?.role !== 'user') return
    try {
      const d = await get('/domains')
      setDomains((Array.isArray(d) ? d : []).filter((x: any) => x.kind !== 'alias').map((x: any) => x.name).sort())
    } catch {}
  }))
  const currentDomain = () => (loc.pathname.startsWith('/domains/') ? decodeURIComponent(loc.pathname.slice(9)) : '')
  // The current page's entry: the same path, or a page under it (/accounts/3), never a
  // neighbour that only starts the same way (/account vs /accounts).
  const isActive = (to: string) => {
    const p = to.split('?')[0]
    return loc.pathname === p || (to !== '/' && loc.pathname.startsWith(p + '/'))
  }
  createEffect(() => { if (!tasks.running.length) setTaskPanel(false) })
  const since = (ts: number) => {
    const s = Math.max(0, Math.round(Date.now() / 1000 - ts))
    return s < 60 ? `${s} s` : s < 3600 ? `${Math.floor(s / 60)} min` : `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`
  }
  async function stopOne(job: { id: number; title: string }) {
    if (!(await confirmAction('Stop task', t('Stop "{0}"? What it was running is stopped at once; a half-done job may need to be run again.', [job.title]), 'Stop'))) return
    try { await stopTask(job.id); toast('Task stopped') } catch (e: any) { toast(e.message, 'error') }
  }

  // Search anywhere: Ctrl+K (Cmd+K on a Mac), or / outside a text field.
  function onKey(e: KeyboardEvent) {
    if (!session.user) return
    const typing = (e.target as HTMLElement)?.closest?.('input, textarea, select, [contenteditable=true], .cm-editor, .xterm')
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); setSearching(!searching()) }
    else if (e.key === '/' && !typing && !searching()) { e.preventDefault(); setSearching(true) }
  }
  onMount(() => document.addEventListener('keydown', onKey))
  onCleanup(() => document.removeEventListener('keydown', onKey))

  // A new page shows a skeleton until its first data has arrived (only if that takes a moment),
  // then its blocks rise in. A thin bar at the top shows any request in progress.
  const [ready, setReady] = createSignal(true)
  const [skeleton, setSkeleton] = createSignal(false)
  let skelTimer = 0
  let doneTimer = 0
  function settle() {
    clearTimeout(skelTimer); clearTimeout(doneTimer)
    setReady(true)
    setSkeleton(false)
  }
  createEffect(on(() => loc.pathname, () => {
    setReady(false)
    clearTimeout(skelTimer); clearTimeout(doneTimer)
    skelTimer = window.setTimeout(() => { if (!ready()) setSkeleton(true) }, 120)
    doneTimer = window.setTimeout(settle, 8000)
    setTimeout(() => { if (net.pending === 0) settle() })
  }))
  createEffect(() => { if (net.pending === 0 && !ready()) settle() })
  const [busy, setBusy] = createSignal(false)
  let busyTimer = 0
  createEffect(on(() => net.pending > 0, (on) => {
    clearTimeout(busyTimer)
    if (on) busyTimer = window.setTimeout(() => setBusy(true), 200)
    else setBusy(false)
  }))
  onCleanup(() => { clearTimeout(skelTimer); clearTimeout(doneTimer); clearTimeout(busyTimer) })

  // The menu button: on phones it slides the sidebar in; on wide screens it collapses it to a rail.
  function toggleMenu() {
    if (matchMedia('(max-width: 1055px)').matches) setOpen(!open())
    else toggleSidebar()
  }
  createEffect(on(() => loc.pathname + loc.search, () => { setOpen(false); setMenu(false); setDomMenu(false) }, { defer: true }))
  const initials = () => (session.user?.username || '?').slice(0, 2).toUpperCase()

  // Breadcrumbs: Home > Section > Page. Every level links except the last; the page is named as its title is.
  const crumbs = createMemo<{ label: string; to?: string }[]>(() => {
    const p = loc.pathname
    if (p === '/') return []
    const home = { label: lang === 'fr' ? 'Accueil' : 'Home', to: '/' }
    const m = p.match(/^\/p\/([^/]+)\/([^/]+)$/)
    const page = m ? session.pages.find((x: any) => x.addon === m[1] && x.id === m[2]) : null
    // A detail page sits under its list (Domains > example.com).
    const d = p.match(/^\/(domains|accounts|addons)\/(.+)$/)
    if (d) {
      const list = ({ domains: 'Domains', accounts: 'Accounts', addons: 'Addons' } as Record<string, string>)[d[1]]
      return [home, { label: t(list), to: `/${d[1]}` }, { label: decodeURIComponent(d[2]) }]
    }
    for (const g of navGroups()) {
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
    navigate('/login')
  }
  async function back() {
    if (await attempt(() => post('/auth/return'))) {
      await loadSession()
      navigate('/accounts')
    }
  }
  return (
    <>
      <div class="shell" classList={{ auto: autoSidebar(), immersive: props.immersive }}>
        <Show when={session.impersonator && !session.switched}>
          <div class="banner">
            <span>{t('You are signed in as')} <b>{session.user!.username}</b> {t('({0} is acting).', [session.impersonator!.username])}</span>
            <button class="btn sm" onClick={back}>{t('Back to {0}', [session.impersonator!.username])}</button>
          </div>
        </Show>
        <div class="loadbar" classList={{ on: busy() }} />
        <header class="head">
          <Show when={props.immersive} fallback={
            <button class="head-btn menu-btn" onClick={toggleMenu} aria-label={t('Menu')} title={t('Show or hide the menu')}><Icon name={open() ? 'x' : 'panel'} size={20} /></button>
          }>
            {/* The main views have no sidebar: their tiles are the menu. The brand leads home. */}
            <a href="/" class="brand"><BrandMark size={26} /></a>
          </Show>
          <button class="head-search" data-no-busy aria-label={t('Search')} onClick={() => setSearching(true)}>
            <Icon name="search" size={16} /><span>{t('Search…')}</span><kbd>{mac ? '⌘' : 'Ctrl'} K</kbd>
          </button>
          <div class="spacer" />
          <Show when={props.immersive && tasks.running.length}>
            <button class="head-btn head-tasks" title={t('See and stop running tasks')} onClick={() => setTaskPanel(!taskPanel())}>
              <Icon name="list" size={18} /><span class="nav-count">{tasks.running.length}</span>
            </button>
          </Show>
          <Show when={session.user?.role === 'user' && domains().length}>
            <div class="menu-wrap">
              <button class="domain-btn" aria-expanded={domMenu()} onClick={() => setDomMenu(!domMenu())}>
                <Icon name="globe" size={16} /><span>{currentDomain() || t('Domains')}</span><Icon name="chevron" size={14} class="chev" />
              </button>
              <Show when={domMenu()}>
                <div class="menu domain-menu" role="menu">
                  <For each={domains()}>{(d) => <a href={`/domains/${d}`} classList={{ on: d === currentDomain() }}><Icon name="globe" size={15} />{d}</a>}</For>
                </div>
              </Show>
            </div>
          </Show>
          <Show when={showSwitch()}><LevelSwitch /></Show>
          {/* Source code: for the admin of an unbranded panel only, never for a host's customers. */}
          <Show when={session.user?.role === 'admin' && !customName() && !brandLogo()}>
            <a class="head-btn" href="https://github.com/toscani-tenekeu/litepanel" target="_blank" rel="noopener noreferrer" title={t('Source code on GitHub')} aria-label={t('Source code on GitHub')}>
              <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 .5a11.5 11.5 0 0 0-3.64 22.41c.58.1.79-.25.79-.56v-2c-3.2.7-3.88-1.37-3.88-1.37-.53-1.33-1.28-1.69-1.28-1.69-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.71 1.26 3.37.96.1-.75.4-1.26.73-1.55-2.55-.29-5.24-1.28-5.24-5.69 0-1.26.45-2.29 1.19-3.09-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.77 0c2.2-1.49 3.17-1.18 3.17-1.18.63 1.59.23 2.76.11 3.05.74.8 1.19 1.83 1.19 3.09 0 4.42-2.69 5.39-5.26 5.68.41.36.78 1.06.78 2.14v3.17c0 .31.21.67.8.56A11.5 11.5 0 0 0 12 .5z" /></svg>
            </a>
          </Show>
          <button class="head-btn" onClick={toggleTheme} title={t(isDark() ? 'Light mode' : 'Dark mode')} aria-label={t(isDark() ? 'Light mode' : 'Dark mode')}>
            <Icon name={isDark() ? 'sun' : 'moon'} size={20} />
          </button>
          <div class="menu-wrap">
            <button class="avatar" aria-expanded={menu()} aria-label={t('Account')} onClick={() => setMenu(!menu())}>{initials()}</button>
            <Show when={menu()}>
              <div class="menu" role="menu">
                <div class="who">
                  <b>{session.user!.username}</b>
                  <div class="muted small">{t(session.user!.role)} · {session.hostname}</div>
                </div>
                <a href="/account"><Icon name="user" />{t('My account')}</a>
                <a href="/security"><Icon name="lock" />{t('Security')}</a>
                <a href="/audit"><Icon name="history" />{t('Activity')}</a>
                <Show when={brand.help_url}><a href={brand.help_url} target="_blank" rel="noopener"><Icon name="chevron" />{t('Help')}</a></Show>
                <Show when={showSwitch()}>
                  <button onClick={() => (session.switched ? goManager() : goUser())}><Icon name="user" />{session.switched ? t(managerRole() === 'reseller' ? 'Back to reseller level' : 'Back to admin level') : t('Switch to user level')}</button>
                </Show>
                <button onClick={logout}><Icon name="logout" />{t('Sign out')}</button>
              </div>
            </Show>
          </div>
        </header>
        <Show when={open()}><div class="scrim" onClick={() => setOpen(false)} /></Show>
        <Show when={taskPanel() && (tasks.running.length || work.slow)}>
          <div class="task-panel" role="dialog" aria-label={t('Running tasks')}>
            <div class="spread"><b>{t('Running now')}</b><button class="btn sm ghost icon" aria-label={t('Close')} onClick={() => setTaskPanel(false)}><Icon name="x" size={15} /></button></div>
            <For each={tasks.running}>
              {(job) => (
                <div class="task-row">
                  <span class="spin" />
                  <div class="grow">
                    <div class="task-title">{job.title}</div>
                    <div class="muted small">{since(job.created_at)}<Show when={session.user?.role === 'admin' && job.created_by !== session.user?.username}> · {job.created_by}</Show></div>
                  </div>
                  <button class="btn sm danger" onClick={() => stopOne(job)}><Icon name="stop" size={14} />{t('Stop')}</button>
                </div>
              )}
            </For>
            <a href="/tasks" class="small" onClick={() => setTaskPanel(false)}>{t('All tasks')}</a>
          </div>
        </Show>
        <Show when={net.orphan && !work.slow}><div class="working-bar" role="status"><span class="spin" />{t('Working…')}</div></Show>
        <Show when={work.slow}>
          <div class="working-bar" role="status">
            <span class="spin" />{t('Working…')}
            <button class="btn sm danger" onClick={stopAll}><Icon name="stop" size={14} />{t('Stop')}</button>
          </div>
        </Show>
        <Show when={!props.immersive}>
          <aside class="side" classList={{ open: open() }}>
            <nav class="nav">
              <For each={navGroups()}>
                {(grp) => (
                  <>
                    <Show when={grp.title}><div class="group">{t(grp.title)}</div></Show>
                    <For each={grp.items}>
                      {(i) => (
                        <a href={i.to} title={t(i.label)} classList={{ active: isActive(i.to) }}>
                          <FeatureIcon look={lookFor(i.key || i.to, i.icon, i.logo)} size={14} bare /><span>{t(i.label)}</span>
                          <Show when={i.to === '/tasks' && tasks.running.length}>
                            <button class="nav-count" title={t('See and stop running tasks')} onClick={(e) => { e.preventDefault(); e.stopPropagation(); setTaskPanel(!taskPanel()) }}>{tasks.running.length}</button>
                          </Show>
                        </a>
                      )}
                    </For>
                  </>
                )}
              </For>
            </nav>
            <a href="/" class="side-brand" title={brand.name || 'litePanel'}><BrandMark size={24} /></a>
          </aside>
        </Show>
        <div class="main">
          <div class="content" classList={{ waiting: !ready() }}>
            <Show when={crumbs().length}>
              <nav class="crumbs" aria-label={t('Breadcrumb')}>
                <For each={crumbs()}>
                  {(c, n) => (
                    <>
                      <Show when={n()}><Icon name="chevron" size={12} class="crumb-sep" /></Show>
                      <Show when={c.to} fallback={<span class="crumb-here" aria-current="page">{c.label}</span>}>
                        <a href={c.to} class="crumb-link">{c.label}</a>
                      </Show>
                    </>
                  )}
                </For>
              </nav>
            </Show>
            <Show when={skeleton()}>
              <div class="skel-page" aria-busy="true" aria-label={t('Loading')}>
                <div class="skel skel-title" /><div class="skel skel-line" />
                <div class="grid g4"><For each={[1, 2, 3, 4]}>{() => <div class="skel skel-tile" />}</For></div>
                <div class="skel-panel">
                  <div class="skel skel-head" />
                  <For each={[1, 2, 3, 4, 5]}>{() => <div class="skel-row"><div class="skel" /><div class="skel" /><div class="skel" /><div class="skel" /></div>}</For>
                </div>
              </div>
            </Show>
            {props.children}
          </div>
        </div>
      </div>

      <Show when={searching() && session.user}><SearchPalette onClose={() => setSearching(false)} /></Show>
    </>
  )
}
