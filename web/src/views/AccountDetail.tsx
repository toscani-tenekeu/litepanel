import { For, onMount, Show } from 'solid-js'
import { createMutable } from 'solid-js/store'
import { useNavigate, useParams } from '@solidjs/router'
import Icon from '../components/Icon'
import FeaturePicker from '../components/FeaturePicker'
import Meter from '../components/Meter'
import { t } from '../i18n'
import { session, get, post, patch, del, attempt, confirmAction, loadSession, toast, date, mb, limit } from '../api'

const used = (n: number) => (n ? mb(n) : '0 MB')

// One page per account: a new id starts the page afresh.
export default function AccountDetail() {
  const params = useParams()
  return <Show when={params.id} keyed>{(id) => <Detail id={Number(id)} />}</Show>
}

function Detail(props: { id: number }) {
  const navigate = useNavigate()
  const id = props.id
  const s = createMutable({
    a: null as any,
    packages: [] as any[],
    email: '',
    password: '',
    pkg: null as number | null,
    domains: [] as any[],
    features: [] as any[],
    off: [] as string[],
    busy: false,
  })
  const canLoginAs = () => session.user?.role !== 'reseller' || session.policies?.reseller_login_as !== false

  async function load() {
    const [acc, pk, ds, fe] = await Promise.all([get(`/accounts/${id}`), get('/packages'), get('/domains'), get('/packages/features').catch(() => [])])
    s.features = fe
    s.off = [...(acc.off || [])]
    s.a = acc
    s.packages = pk
    s.domains = ds.filter((d: any) => d.user_id === id)
    s.email = acc.email
    s.pkg = acc.package_id
  }
  onMount(load)

  const choices = () => s.packages.filter((p) => s.a && p.kind === s.a.role && (session.user?.role === 'admin' ? p.owner_id == null : true))

  async function save(e: Event) {
    e.preventDefault()
    let r: any
    const body: any = { email: s.email }
    if (s.password) body.password = s.password
    if (s.pkg !== s.a.package_id) body.package_id = s.pkg
    if (s.a.role === 'user') body.off = [...s.off]
    s.busy = true
    const okd = await attempt(async () => (r = await patch(`/accounts/${id}`, body)), 'Saved')
    s.busy = false
    if (okd) {
      if (r.warning) toast(r.warning, 'error')
      s.password = ''
      load()
    }
  }

  async function toggle() {
    const on = s.a.status === 'active'
    if (on && !(await confirmAction('Suspend account', t('Suspend {0}? They cannot sign in and their processes stop.', [s.a.username]) + (s.a.role === 'reseller' ? ' ' + t('All accounts of this reseller are suspended too.') : ''), 'Suspend'))) return
    if (await attempt(() => post(`/accounts/${id}/${on ? 'suspend' : 'unsuspend'}`), on ? 'Account suspended' : 'Account active again')) load()
  }

  async function remove() {
    if (!(await confirmAction('Delete account', t('Delete {0} and all its files and domains? This cannot be undone.', [s.a.username]), 'Delete'))) return
    if (await attempt(() => del(`/accounts/${id}`), 'Account deleted')) navigate('/accounts')
  }

  async function loginAs() {
    if (!(await confirmAction('Log in as', t("Open {0}'s panel? You act as this account (it is recorded in Activity) until you go back.", [s.a.username]), 'Log in as'))) return
    if (await attempt(() => post(`/accounts/${id}/login-as`))) {
      await loadSession()
      navigate('/')
    }
  }

  return (
    <Show when={s.a}>
      {(a) => (
        <>
          <div class="page-head">
            <div>
              <div class="row"><h1>{a().username}</h1>
                <Show when={a().personal_of_name}><span class="badge" title={t('Personal account of {0}', [a().personal_of_name])}>{t('Personal')}</span></Show>
                <span class={`badge ${a().role === 'reseller' ? 'brand' : a().role === 'admin' ? 'bad' : ''}`}>{t(a().role)}</span>
                <span class={`badge ${a().status === 'active' ? 'ok' : 'warn'}`}>{t(a().status)}</span></div>
              <p>{t('Created {0}', [date(a().created_at)])}{a().parent ? ' ' + t('by {0}', [a().parent]) : ''}{a().system_user ? ' ' + t('· Linux user {0}, home /home/{1}', [a().username, a().username]) : ''}</p>
              <Show when={a().personal_of_name}><p class="muted small m0">{t('Personal account of {0}', [a().personal_of_name])}</p></Show>
            </div>
            <Show when={a().id !== session.user?.id}>
              <div class="row">
                <Show when={canLoginAs()}><button class="btn" onClick={loginAs}><Icon name="login" />{t('Log in as')}</button></Show>
                <button class="btn" onClick={toggle}>{a().status === 'active' ? t('Suspend') : t('Unsuspend')}</button>
                <button class="btn danger" onClick={remove}><Icon name="trash" />{t('Delete')}</button>
              </div>
            </Show>
          </div>

          <div class="grid g2">
            <form class="card form" onSubmit={save}>
              <h2>{t('Details')}</h2>
              <label class="field"><span>{t('Email')}</span><input value={s.email || ''} onInput={(e) => (s.email = e.currentTarget.value)} type="email" /></label>
              <Show when={a().role !== 'admin'}>
                <label class="field"><span>{t('Package')}</span>
                  <select onChange={(e) => (s.pkg = Number(e.currentTarget.value))}><For each={choices()}>{(p) => <option value={p.id} selected={s.pkg === p.id}>{p.name}</option>}</For></select>
                </label>
              </Show>
              <Show when={a().role === 'user' && s.features.length}>
                <div class="field">
                  <span>{t('Features')}</span>
                  <FeaturePicker value={s.off} onChange={(v) => (s.off = v)} features={s.features} locked={a().off_above} />
                  <small>{t('Greyed out: not in its package or above. Untick to take a feature away from this account only.')}</small>
                </div>
              </Show>
              <label class="field"><span>{t('New password')}</span><input value={s.password} onInput={(e) => (s.password = e.currentTarget.value)} type="password" autocomplete="new-password" minlength="10" placeholder={t('Leave empty to keep')} />
                <small>{t('Setting a password signs the account out everywhere.')}</small></label>
              <div><button class="btn primary" disabled={s.busy}><Show when={s.busy}><span class="spin" /></Show>{t('Save')}</button></div>
            </form>

            <Show when={a().package_limits}>
              {(L) => (
                <div class="card">
                  <h2>{t('Package: {0}', [L().name])}</h2>
                  <table><tbody>
                    <tr><td class="muted">{t('Disk')}</td><td>
                      <Show when={a().usage?.disk_mb != null} fallback={mb(L().disk_mb)}>{used(a().usage.disk_mb)} / {L().disk_mb ? mb(L().disk_mb) : t('Unlimited')}<Meter used={a().usage.disk_mb} total={L().disk_mb || 0} /></Show></td></tr>
                    <Show when={a().usage?.inodes != null && L().inodes}>
                      <tr><td class="muted">{t('Files')}</td><td>{a().usage.inodes.toLocaleString()} / {L().inodes.toLocaleString()}<Meter used={a().usage.inodes} total={L().inodes} /></td></tr>
                    </Show>
                    <tr><td class="muted">{t('Bandwidth')}</td><td>
                      <Show when={a().usage} fallback={mb(L().bandwidth_mb)}>{t('{0} this month', [used(a().usage.bandwidth_mb)])} / {L().bandwidth_mb ? mb(L().bandwidth_mb) : t('Unlimited')}<Meter used={a().usage.bandwidth_mb || 0} total={L().bandwidth_mb || 0} /></Show></td></tr>
                    <tr><td class="muted">{t('Domains / subdomains / aliases')}</td><td>{limit(L().domains)} / {limit(L().subdomains)} / {limit(L().aliases)}</td></tr>
                    <tr><td class="muted">{t('CPU / memory')}</td><td>{L().cpu_pct ? L().cpu_pct + '%' : t('Unlimited')} / {mb(L().ram_mb)}</td></tr>
                    <Show when={a().role === 'reseller'}><tr><td class="muted">{t('Accounts')}</td><td>{t('{0} of {1}', [a().users, limit(L().max_users)])}</td></tr></Show>
                  </tbody></table>
                </div>
              )}
            </Show>
          </div>

          <Show when={a().role === 'user'}>
            <div class="card flush mt-4">
              <div class="card-head"><h2>{t('Domains')}</h2><span class="muted small">{s.domains.length}</span><button class="btn sm" onClick={() => navigate(`/domains?new=1&user=${id}`)}><Icon name="plus" size={15} />{t('Add domain')}</button></div>
              <table>
                <tbody>
                  <For each={s.domains}>{(d) => <tr class="pointer" onClick={() => navigate(`/domains/${d.name}`)}><td><b>{d.name}</b></td><td><span class="badge">{t(d.kind)}</span></td><td class="muted small">{date(d.created_at)}</td></tr>}</For>
                </tbody>
              </table>
              <Show when={!s.domains.length}><div class="empty">{t('No domains yet.')}</div></Show>
            </div>
          </Show>
        </>
      )}
    </Show>
  )
}
