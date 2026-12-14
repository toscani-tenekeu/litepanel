import { For, onCleanup, onMount, Show } from 'solid-js'
import { createMutable } from 'solid-js/store'
import { useNavigate, useSearchParams } from '@solidjs/router'
import Icon from '../components/Icon'
import Modal from '../components/Modal'
import Overview from '../components/layout/Overview'
import FeaturePicker from '../components/FeaturePicker'
import Meter from '../components/Meter'
import { session, get, post, patch, del, attempt, loadSession, inUrl, copy, date, ago, confirmAction, limit, mb, toast } from '../api'
import { locale, t } from '../i18n'

type Sort = 'username' | 'created_at' | 'domains' | 'disk'
const blankForm = () => ({ username: '', email: '', password: '', role: 'user', package_id: null as number | null, off: [] as string[] })
const initials = (n: string) => n.slice(0, 2).toUpperCase()
const when = (ts: number) => (Date.now() / 1000 - ts < 30 * 86400 ? ago(ts) : new Date(ts * 1000).toLocaleDateString(locale(), { dateStyle: 'medium' }))
const used = (n: number) => (n ? mb(n) : '0 MB')

export default function Accounts() {
  const navigate = useNavigate()
  const [query] = useSearchParams()
  const [tab, setTab] = inUrl('tab', 'all', ['all', 'user', 'reseller', 'admin', 'suspended'])
  const isAdmin = () => session.user?.role === 'admin'
  const canLoginAs = () => session.user?.role !== 'reseller' || session.policies?.reseller_login_as !== false
  const panelUrl = location.origin
  const s = createMutable({
    list: [] as any[],
    packages: [] as any[],
    features: [] as any[],
    q: '',
    show: false,
    created: null as { username: string; password: string; warning?: string; role: string } | null,
    busy: false,
    form: blankForm(),
    sort: 'username' as Sort,
    asc: true,
    // Row menu and the two small forms it opens.
    menu: null as number | null,
    sub: null as { kind: 'package' | 'password'; a: any } | null,
    newPkg: null as number | null,
    newPass: '',
    subBusy: false,
  })
  const createdId = () => s.list.find((a) => a.username === s.created?.username)?.id
  // Off for the new account whatever is ticked: its package's, and the creator's own.
  const locked = () => [...(s.packages.find((p) => p.id === s.form.package_id)?.off || []), ...(session.features_off || [])]

  async function load() {
    const [l, p, f] = await Promise.all([get('/accounts'), get('/packages'), get('/packages/features').catch(() => [])])
    s.list = l
    s.packages = p
    s.features = f
  }
  const closeMenu = (e: Event) => {
    if (!(e.target as HTMLElement).closest('.menu-wrap')) s.menu = null
  }
  // ?new=1 (from search): open the form at once.
  onMount(async () => {
    document.addEventListener('click', closeMenu)
    await load()
    if (query.new) open()
  })
  onCleanup(() => document.removeEventListener('click', closeMenu))

  function sortBy(k: Sort) {
    if (s.sort === k) s.asc = !s.asc
    else {
      s.sort = k
      s.asc = k === 'username'
    }
  }
  const rows = () => {
    const n = s.q.toLowerCase()
    const f = s.list.filter((a) => (tab() === 'all' || (tab() === 'suspended' ? a.status === 'suspended' : a.role === tab())) && (!n || a.username.includes(n) || (a.email || '').toLowerCase().includes(n)))
    const d = s.asc ? 1 : -1
    const k = s.sort
    return f.sort((x, y) => d * (k === 'username' ? x.username.localeCompare(y.username) : k === 'disk' ? (x.usage?.disk_mb || 0) - (y.usage?.disk_mb || 0) : (x[k] || 0) - (y[k] || 0)))
  }
  // Disk used against the account's package, from the values the panel caches (about 5 minutes old).
  const diskLimit = (a: any) => s.packages.find((p) => p.id === a.package_id)?.disk_mb || 0
  const diskPct = (a: any) => (diskLimit(a) && a.usage?.disk_mb != null ? (a.usage.disk_mb / diskLimit(a)) * 100 : 0)
  // A reseller's own package, and what it has given out to its accounts.
  const own = () => session.package
  const given = (f: string) => s.list.reduce((n, a) => n + (s.packages.find((p) => p.id === a.package_id)?.[f] || 0), 0)
  const choices = () => s.packages.filter((p) => p.kind === s.form.role && (isAdmin() ? p.owner_id == null : true))
  const pkgChoices = () => s.packages.filter((p) => s.sub && p.kind === s.sub.a.role && (isAdmin() ? p.owner_id == null : true))

  function open() {
    s.form = blankForm()
    s.show = true
  }

  async function create(e: Event) {
    e.preventDefault()
    s.busy = true
    const f = { ...s.form, off: [...s.form.off], package_id: s.form.role === 'admin' ? null : s.form.package_id }
    let r: any
    const okd = await attempt(async () => (r = await post('/accounts', f)))
    s.busy = false
    if (!okd) return
    s.show = false
    s.created = { username: f.username, password: r.password, warning: r.warning, role: f.role }
    if (!r.password && !r.warning) {
      s.created = null
      toast('Account created')
    }
    load()
  }

  function loginNew() {
    const a = s.list.find((x) => x.username === s.created?.username)
    s.created = null
    if (a) loginAs(a)
  }

  async function loginAs(a: any) {
    if (!(await confirmAction('Log in as', t("Open {0}'s panel? You act as this account (it is recorded in Activity) until you go back.", [a.username]), 'Log in as', false))) return
    if (await attempt(() => post(`/accounts/${a.id}/login-as`))) {
      await loadSession()
      navigate('/')
    }
  }

  function openSub(kind: 'package' | 'password', a: any) {
    s.menu = null
    s.newPkg = a.package_id
    s.newPass = ''
    s.sub = { kind, a }
  }
  async function saveSub(e: Event) {
    e.preventDefault()
    const a = s.sub!.a
    const body = s.sub!.kind === 'package' ? { package_id: s.newPkg } : { password: s.newPass }
    let r: any
    s.subBusy = true
    const okd = await attempt(async () => (r = await patch(`/accounts/${a.id}`, body)), 'Saved')
    s.subBusy = false
    if (okd) {
      if (r?.warning) toast(r.warning, 'error')
      s.sub = null
      load()
    }
  }
  async function toggle(a: any) {
    s.menu = null
    const on = a.status === 'active'
    if (on && !(await confirmAction('Suspend account', t('Suspend {0}? They cannot sign in and their processes stop.', [a.username]) + (a.role === 'reseller' ? ' ' + t('All accounts of this reseller are suspended too.') : ''), 'Suspend'))) return
    if (await attempt(() => post(`/accounts/${a.id}/${on ? 'suspend' : 'unsuspend'}`), on ? 'Account suspended' : 'Account active again')) load()
  }
  async function remove(a: any) {
    s.menu = null
    if (!(await confirmAction('Delete account', t('Delete {0} and all its files and domains? This cannot be undone.', [a.username]), 'Delete'))) return
    if (await attempt(() => del(`/accounts/${a.id}`), 'Account deleted')) load()
  }

  const SortBtn = (p: { k: Sort; label: string }) => (
    <button class="acc-sort" classList={{ on: s.sort === p.k }} onClick={() => sortBy(p.k)}>
      {t(p.label)}
      <Show when={s.sort === p.k}><Icon name="chevron" size={14} class={s.asc ? 'sort-ico up' : 'sort-ico'} /></Show>
    </button>
  )
  const RailMeter = (p: { label: string; text: string; used: number; total: number }) => (
    <div class="rail-meter"><div class="spread"><span>{t(p.label)}</span><span>{p.text}</span></div><Meter used={p.used} total={p.total || 0} /></div>
  )
  const roleTabs = () => (isAdmin() ? ['all', 'user', 'reseller', 'admin'] : ['all'])

  return (
    <>
      <div class="page-head">
        <div><h1>{t('Accounts')}</h1><p>{isAdmin() ? t('Every admin, reseller and user on this server.') : t('The accounts you manage.')}</p></div>
      </div>

      <Overview rail={<>
        <div class="rail-sec">
          <button class="btn primary" onClick={open}><Icon name="plus" />{t('New account')}</button>
          <input value={s.q} onInput={(e) => (s.q = e.currentTarget.value)} class="search" placeholder={t('Search accounts')} />
        </div>
        <div class="rail-sec">
          <h3>{t('Accounts')}</h3>
          <For each={roleTabs()}>
            {(r) => (
              <button class="rail-filter" classList={{ on: tab() === r }} onClick={() => setTab(r as any)}>
                <span>{t(r === 'all' ? 'All' : r[0].toUpperCase() + r.slice(1) + 's')}</span><span>{r === 'all' ? s.list.length : s.list.filter((a) => a.role === r).length}</span>
              </button>
            )}
          </For>
          <button class="rail-filter" classList={{ on: tab() === 'suspended' }} onClick={() => setTab('suspended')}><span>{t('Suspended')}</span><span>{s.list.filter((a) => a.status === 'suspended').length}</span></button>
        </div>
        <Show when={!isAdmin() && own()}>
          {(o) => (
            <div class="rail-sec">
              <h3>{t('Your allocation')}</h3>
              <RailMeter label="Accounts" text={t('{0} of {1}', [s.list.length, limit(o().max_users)])} used={s.list.length} total={o().max_users} />
              <RailMeter label="Disk" text={`${mb(given('disk_mb'))} / ${mb(o().disk_mb)}`} used={given('disk_mb')} total={o().disk_mb} />
              <RailMeter label="Bandwidth" text={`${mb(given('bandwidth_mb'))} / ${mb(o().bandwidth_mb)}`} used={given('bandwidth_mb')} total={o().bandwidth_mb} />
              <RailMeter label="Domains" text={`${given('domains')} / ${limit(o().domains)}`} used={given('domains')} total={o().domains} />
              <small class="muted">{t('Given out by the packages of your accounts.')}</small>
            </div>
          )}
        </Show>
      </>}>
        <div class="card flush">
          <Show when={rows().length} fallback={<div class="empty">{s.list.length ? t('No account matches your search.') : t('No accounts yet.')}</div>}>
            <div class="acc" classList={{ rs: !isAdmin() }}>
              <div class="acc-row acc-head">
                <SortBtn k="username" label="Account" />
                <Show when={isAdmin()}><span>{t('Role')}</span></Show>
                <span>{t('Package')}</span>
                <SortBtn k="disk" label="Disk" />
                <SortBtn k="domains" label="Domains" />
                <span>{t('Status')}</span>
                <SortBtn k="created_at" label="Created" />
                <span />
              </div>
              <For each={rows()}>
                {(a) => (
                  <div class="acc-row pointer" onClick={() => navigate(`/accounts/${a.id}`)}>
                    <div class="acc-who">
                      <span class="acc-av">{initials(a.username)}</span>
                      <div class="acc-name">
                        <span class="row">
                          <a href={`/accounts/${a.id}`} onClick={(e) => e.stopPropagation()}><b>{a.username}</b></a>
                          <Show when={a.personal_of_name}><span class="badge" title={t('Personal account of {0}', [a.personal_of_name])}>{t('Personal')}</span></Show>
                        </span>
                        <div class="muted small">{a.email || '-'}</div>
                      </div>
                    </div>
                    <Show when={isAdmin()}><span class="acc-role">{t(a.role)}</span></Show>
                    <div class="acc-pkg" data-l={t('Package')}><span>{a.package || '-'}</span><Show when={isAdmin() && a.parent}><div class="muted small">{t('via {0}', [a.parent])}</div></Show></div>
                    <div class="acc-disk" data-l={t('Disk')}>
                      <Show when={a.usage && a.usage.disk_mb != null} fallback={<span class="muted">-</span>}>
                        <Meter used={a.usage.disk_mb} total={diskLimit(a)} />
                        <div class="small" classList={{ 'acc-over': diskPct(a) >= 100 }}>{used(a.usage.disk_mb)} / {diskLimit(a) ? mb(diskLimit(a)) : t('Unlimited')}</div>
                      </Show>
                    </div>
                    <div class="acc-dom" data-l={t('Domains')}><span>{a.domains}</span><Show when={a.role === 'reseller'}><div class="muted small">{t('{0} accounts', [a.users || 0])}</div></Show></div>
                    <span class={`badge ${a.status === 'active' ? 'ok' : 'warn'}`}>{t(a.status)}</span>
                    <span class="muted small acc-date" data-l={t('Created')} title={date(a.created_at)}>{when(a.created_at)}</span>
                    <div class="acc-act" onClick={(e) => e.stopPropagation()}>
                      <Show when={a.id !== session.user?.id}>
                        <Show when={canLoginAs()}><button class="btn sm" onClick={() => loginAs(a)} title={t('Log in as this account')}><Icon name="login" size={15} />{t('Log in as')}</button></Show>
                        <div class="menu-wrap">
                          <button class="btn ghost icon sm" aria-label={t('More actions')} aria-expanded={s.menu === a.id} onClick={() => (s.menu = s.menu === a.id ? null : a.id)}><Icon name="more" size={16} /></button>
                          <Show when={s.menu === a.id}>
                            <div class="menu">
                              <button onClick={() => toggle(a)}><Icon name="power" size={16} />{a.status === 'active' ? t('Suspend') : t('Unsuspend')}</button>
                              <Show when={a.role !== 'admin'}><button onClick={() => openSub('package', a)}><Icon name="package" size={16} />{t('Change package')}</button></Show>
                              <button onClick={() => openSub('password', a)}><Icon name="key" size={16} />{t('Reset password')}</button>
                              <button onClick={() => remove(a)}><Icon name="trash" size={16} />{t('Delete')}</button>
                            </div>
                          </Show>
                        </div>
                      </Show>
                    </div>
                  </div>
                )}
              </For>
            </div>
          </Show>
        </div>
      </Overview>

      <Show when={s.show}>
        <Modal title={t('New account')} onClose={() => (s.show = false)} foot={<>
          <button class="btn" onClick={() => (s.show = false)}>{t('Cancel')}</button>
          <button class="btn primary" form="newacc" disabled={s.busy}><Show when={s.busy}><span class="spin" /></Show>{t('Create account')}</button>
        </>}>
          <form id="newacc" class="form" onSubmit={create}>
            <Show when={isAdmin()}>
              <label class="field"><span>{t('Role')}</span>
                <select onChange={(e) => { s.form.role = e.currentTarget.value; s.form.package_id = null }}>
                  <option value="user" selected={s.form.role === 'user'}>{t('User (hosting account)')}</option>
                  <option value="reseller" selected={s.form.role === 'reseller'}>{t('Reseller')}</option>
                  <option value="admin" selected={s.form.role === 'admin'}>{t('Admin')}</option>
                </select>
              </label>
            </Show>
            <label class="field"><span>{t('Username')}</span><input value={s.form.username} onInput={(e) => (s.form.username = e.currentTarget.value)} required pattern="[a-z][a-z0-9]{2,15}" autocomplete="off" />
              <small>{t('3 to 16 lowercase letters or digits. For users, this is also the Linux account name.')}</small></label>
            <label class="field"><span>{t('Email')}</span><input value={s.form.email} onInput={(e) => (s.form.email = e.currentTarget.value)} type="email" /></label>
            <label class="field"><span>{t('Password')}</span><input value={s.form.password} onInput={(e) => (s.form.password = e.currentTarget.value)} type="password" autocomplete="new-password" minlength="10" />
              <small>{t('Leave empty to generate one.')}</small></label>
            <Show when={s.form.role !== 'admin'}>
              <label class="field"><span>{t('Package')}</span>
                <select required onChange={(e) => (s.form.package_id = e.currentTarget.value ? Number(e.currentTarget.value) : null)}>
                  <option value="" disabled selected={s.form.package_id == null}>{t('Pick a package')}</option>
                  <For each={choices()}>{(p) => <option value={p.id} selected={s.form.package_id === p.id}>{p.name}</option>}</For>
                </select>
                <Show when={!choices().length}><small>{t('No {0} package yet.', [t(s.form.role)])} <a href="/packages">{t('Create one first.')}</a></small></Show>
              </label>
            </Show>
            <Show when={s.form.role === 'user' && s.form.package_id && s.features.length}>
              <div class="field">
                <span>{t('Features')}</span>
                <FeaturePicker value={s.form.off} onChange={(v) => (s.form.off = v)} features={s.features} locked={locked()} />
                <small>{t('Untick what this account should not get. What its package or your own account lacks cannot be given.')}</small>
              </div>
            </Show>
          </form>
        </Modal>
      </Show>

      <Show when={s.sub}>
        {(sub) => (
          <Modal title={sub().kind === 'package' ? t('Change package') : t('Reset password')} onClose={() => (s.sub = null)} foot={<>
            <button class="btn" onClick={() => (s.sub = null)}>{t('Cancel')}</button>
            <button class="btn primary" form="subf" disabled={s.subBusy}><Show when={s.subBusy}><span class="spin" /></Show>{t('Save')}</button>
          </>}>
            <form id="subf" class="form" onSubmit={saveSub}>
              <p class="m0 muted">{sub().a.username}</p>
              <Show when={sub().kind === 'package'} fallback={
                <label class="field"><span>{t('New password')}</span><input value={s.newPass} onInput={(e) => (s.newPass = e.currentTarget.value)} type="password" autocomplete="new-password" minlength="10" required />
                  <small>{t('Setting a password signs the account out everywhere.')}</small></label>
              }>
                <label class="field"><span>{t('Package')}</span>
                  <select onChange={(e) => (s.newPkg = Number(e.currentTarget.value))}><For each={pkgChoices()}>{(p) => <option value={p.id} selected={s.newPkg === p.id}>{p.name}</option>}</For></select></label>
              </Show>
            </form>
          </Modal>
        )}
      </Show>

      <Show when={s.created}>
        {(c) => (
          <Modal title={t('Account created')} onClose={() => (s.created = null)} foot={<>
            <Show when={c().role === 'user'}><button class="btn" onClick={() => navigate(`/domains?new=1&user=${createdId()}`)}>{t('Add its first domain')}</button></Show>
            <Show when={createdId() && canLoginAs()}><button class="btn" onClick={loginNew}><Icon name="login" size={15} />{t('Log in as')}</button></Show>
            <button class="btn primary" onClick={() => (s.created = null)}>{t('Done')}</button>
          </>}>
            <div class="stack">
              <Show when={c().password}>
                <p class="m0">{t('Share these sign-in details with the account owner. The password is shown only once.')}</p>
                <div class="secret">{t('Panel: {0}', [panelUrl])}<br />{t('Username: {0}', [c().username])}<br />{t('Password: {0}', [c().password])}</div>
                <div class="row">
                  <button class="btn sm" onClick={() => copy(panelUrl)}><Icon name="copy" size={14} />{t('Copy address')}</button>
                  <button class="btn sm" onClick={() => copy(c().username)}><Icon name="copy" size={14} />{t('Copy username')}</button>
                  <button class="btn sm" onClick={() => copy(c().password)}><Icon name="copy" size={14} />{t('Copy password')}</button>
                </div>
              </Show>
              <Show when={c().warning}><div class="note warn">{c().warning}</div></Show>
            </div>
          </Modal>
        )}
      </Show>
    </>
  )
}
