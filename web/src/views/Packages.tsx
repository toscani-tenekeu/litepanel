import { For, onMount, Show } from 'solid-js'
import { createMutable } from 'solid-js/store'
import Icon from '../components/Icon'
import Modal from '../components/Modal'
import Overview from '../components/layout/Overview'
import BrandIcon from '../components/BrandIcon'
import FeaturePicker from '../components/FeaturePicker'
import { logoFor } from '../logos'
import { session, get, post, put, del, attempt, confirmAction, inUrl, toast, mb, limit, num } from '../api'
import { learn, t } from '../i18n'

const blank = () => ({ id: 0, name: '', kind: 'user', disk_mb: 1024, bandwidth_mb: 10240, domains: 1, subdomains: 5, aliases: 5, inodes: 0, cpu_pct: 100, ram_mb: 1024, max_users: 0, off: ['vps', 'docker'], limits: {} as Record<string, number>, owner_id: null as number | null })
const fields = [
  ['disk_mb', 'Disk (MB)'], ['bandwidth_mb', 'Bandwidth per month (MB)'], ['domains', 'Domains'], ['subdomains', 'Subdomains'],
  ['aliases', 'Domain aliases'], ['inodes', 'Files (inodes)'], ['cpu_pct', 'CPU (% of one core)'], ['ram_mb', 'Memory (MB)'],
] as const

export default function Packages() {
  const isAdmin = () => session.user?.role === 'admin'
  const [kind, setKind] = inUrl('kind', 'all', ['all', 'user', 'reseller'])
  const s = createMutable({
    list: [] as any[],
    edit: null as any,
    busy: false,
    features: [] as any[],
    // Limits enabled addons declare (VPS count...), stored per package in `limits`.
    addonLimits: [] as any[],
    expanded: [] as number[],
    // The admin can make packages for a reseller.
    resellers: [] as any[],
  })
  const toggleFeatures = (id: number) => (s.expanded = s.expanded.includes(id) ? s.expanded.filter((x) => x !== id) : [...s.expanded, id])
  const shown = () => s.list.filter((p) => kind() === 'all' || p.kind === kind())
  const allowed = (p: any) => s.features.filter((f) => !(p.off || []).includes(f.id))
  // Features a reseller's own package leaves out stay out of the packages it sells.
  const ownOff = (): string[] => (session.user?.role === 'reseller' ? session.features_off || [] : [])
  // A reseller may be barred from making its own packages.
  const canEdit = () => session.user?.role !== 'reseller' || session.policies?.reseller_packages !== false

  async function load() {
    s.list = await get('/packages')
    s.features = await get('/packages/features').catch(() => [])
    s.addonLimits = await get('/packages/limits').catch(() => [])
    learn(s.addonLimits)
    if (isAdmin()) s.resellers = (await get('/accounts').catch(() => [])).filter((a: any) => a.role === 'reseller')
  }
  onMount(load)
  const openEdit = (p: any) => (s.edit = { ...p, off: [...(p.off || [])], limits: { ...(p.limits || {}) } })

  async function save(e: Event) {
    e.preventDefault()
    s.busy = true
    const p = { ...s.edit, off: [...s.edit.off] }
    // An empty box means unlimited (0).
    p.limits = Object.fromEntries(Object.entries(s.edit.limits || {}).map(([k, v]) => [k, Number(v) || 0]))
    let r: any
    const okd = await attempt(async () => (r = p.id ? await put(`/packages/${p.id}`, p) : await post('/packages', p)), p.id ? 'Package saved' : 'Package created')
    s.busy = false
    if (!okd) return
    for (const w of r.warnings || []) toast(w, 'error')
    s.edit = null
    load()
  }

  async function remove(p: any) {
    if (!(await confirmAction('Delete package', t('Delete the package {0}?', [p.name]), 'Delete'))) return
    if (await attempt(() => del(`/packages/${p.id}`), 'Package deleted')) load()
  }

  return (
    <>
      <div class="page-head">
        <div><h1>{t('Packages')}</h1><p>{canEdit() ? t('Limits you give to accounts. 0 means unlimited.') : t('The server admin makes your packages. You choose one for each new account.')}</p></div>
      </div>

      <Overview rail={<>
        <Show when={canEdit()}>
          <div class="rail-sec"><button class="btn primary" onClick={() => (s.edit = blank())}><Icon name="plus" />{t('New package')}</button></div>
        </Show>
        <div class="rail-sec">
          <h3>{t('Packages')}</h3>
          <For each={isAdmin() ? (['all', 'user', 'reseller'] as const) : (['all'] as const)}>
            {(k) => (
              <button class="rail-filter" classList={{ on: kind() === k }} onClick={() => setKind(k)}>
                <span>{t(k === 'all' ? 'All' : k === 'user' ? 'User packages' : 'Reseller packages')}</span><span>{k === 'all' ? s.list.length : s.list.filter((p) => p.kind === k).length}</span>
              </button>
            )}
          </For>
          <div class="rail-row"><span>{t('Accounts on them')}</span><span>{s.list.reduce((n, p) => n + (p.users || 0), 0)}</span></div>
        </div>
      </>}>
        <div class="dom-grid">
          <For each={shown()}>
            {(p) => (
              <div class="dom-card pkg-card">
                <div class="spread ai-start">
                  <div><div class="dom-name">{p.name}</div>
                    <div class="muted small">{t(p.kind === 'reseller' ? 'Reseller package' : 'User package')}{isAdmin() ? ` · ${p.owner || t('admin')}` : ''} · {t('{0} accounts', [p.users])}</div></div>
                  <Show when={canEdit()}>
                    <div class="row" style={{ gap: '2px', 'flex-wrap': 'nowrap' }}>
                      <button class="btn sm icon ghost" title={t('Edit')} onClick={() => openEdit(p)}><Icon name="edit" size={15} /></button>
                      <button class="btn sm icon ghost danger" title={t('Delete')} onClick={() => remove(p)}><Icon name="trash" size={15} /></button>
                    </div>
                  </Show>
                </div>
                <div class="pkg-limits">
                  <div><span>{t('Disk')}</span><b>{mb(p.disk_mb)}</b></div>
                  <div><span>{t('Bandwidth')}</span><b>{mb(p.bandwidth_mb)}</b></div>
                  <div><span>{t('Domains')}</span><b>{limit(p.domains)}</b></div>
                  <div><span>{t('CPU')}</span><b>{p.cpu_pct ? p.cpu_pct + '%' : t('Unlimited')}</b></div>
                  <div><span>{t('Memory')}</span><b>{mb(p.ram_mb)}</b></div>
                  <Show when={p.kind === 'reseller'}><div><span>{t('Max accounts')}</span><b>{limit(p.max_users)}</b></div></Show>
                  <For each={s.addonLimits}>{(l) => <div><span>{t(l.label)}</span><b>{limit(p.limits?.[l.id] || 0)}</b></div>}</For>
                </div>
                <Show when={s.features.length}>
                  <div class="pkg-features">
                    <button class="pkg-sum" aria-expanded={s.expanded.includes(p.id)} onClick={() => toggleFeatures(p.id)}>
                      <Icon name="chevron" size={13} class={s.expanded.includes(p.id) ? 'sort-ico up' : 'sort-ico'} />{t('{0} features', [allowed(p).length])} · {t('{0} off', [s.features.length - allowed(p).length])}
                    </button>
                    <Show when={s.expanded.includes(p.id)}>
                      <For each={allowed(p)}>{(f) => <span class="pkg-feature" title={f.name}><Show when={logoFor(f.id)}><BrandIcon name={f.id} size={13} /></Show>{t(f.name)}</span>}</For>
                      <Show when={!allowed(p).length}><span class="muted small">{t('No features')}</span></Show>
                    </Show>
                  </div>
                </Show>
              </div>
            )}
          </For>
        </div>
        <Show when={!shown().length}><div class="empty">{t('No packages yet. Create one before adding accounts.')}</div></Show>
      </Overview>

      <Show when={s.edit}>
        {(ed) => (
          <Modal title={t(ed().id ? 'Edit package' : 'New package')} onClose={() => (s.edit = null)} foot={<>
            <button class="btn" onClick={() => (s.edit = null)}>{t('Cancel')}</button>
            <button class="btn primary" form="pkg" disabled={s.busy}><Show when={s.busy}><span class="spin" /></Show>{t('Save')}</button>
          </>}>
            <form id="pkg" class="form" onSubmit={save}>
              <label class="field"><span>{t('Name')}</span><input value={ed().name} onInput={(e) => (ed().name = e.currentTarget.value)} required maxlength="60" /></label>
              <Show when={isAdmin() && !ed().id}>
                <label class="field"><span>{t('Type')}</span>
                  <select onChange={(e) => (ed().kind = e.currentTarget.value)}><option value="user" selected={ed().kind === 'user'}>{t('User package')}</option><option value="reseller" selected={ed().kind === 'reseller'}>{t('Reseller package')}</option></select>
                  <Show when={ed().kind === 'reseller'}><small>{t('For resellers, disk, bandwidth and domains are totals they can share among their accounts.')}</small></Show>
                </label>
              </Show>
              <Show when={isAdmin() && !ed().id && ed().kind === 'user' && s.resellers.length}>
                <label class="field"><span>{t('For')}</span>
                  <select onChange={(e) => (ed().owner_id = e.currentTarget.value ? Number(e.currentTarget.value) : null)}>
                    <option value="" selected={ed().owner_id == null}>{t('My own accounts')}</option>
                    <For each={s.resellers}>{(r) => <option value={r.id} selected={ed().owner_id === r.id}>{t('Reseller {0}', [r.username])}</option>}</For>
                  </select>
                  <small>{t('A package made for a reseller shows in its list, so it can use it for its accounts.')}</small>
                </label>
              </Show>
              <div class="form cols">
                <For each={fields}>{([k, label]) => <label class="field"><span>{t(label)}</span><input value={ed()[k]} onInput={(e) => (ed()[k] = num(e.currentTarget.value))} type="number" min="0" /></label>}</For>
                <Show when={ed().kind === 'reseller'}><label class="field"><span>{t('Max accounts')}</span><input value={ed().max_users} onInput={(e) => (ed().max_users = num(e.currentTarget.value))} type="number" min="0" /></label></Show>
                <For each={s.addonLimits}>
                  {(l) => (
                    <label class="field"><span>{t(l.label)}</span><input value={ed().limits[l.id] ?? ''} onInput={(e) => (ed().limits[l.id] = num(e.currentTarget.value))} type="number" min="0" placeholder="0" />
                      <Show when={l.help}><small>{t(l.help)}</small></Show></label>
                  )}
                </For>
              </div>
              <Show when={s.features.length}>
                <div class="field">
                  <span>{t('Features')}</span>
                  <FeaturePicker value={ed().off} onChange={(v) => (ed().off = v)} features={s.features} locked={ownOff()} />
                  <small>{t('Accounts on this package see only what is ticked. VPS and Docker use real server resources, so give them only to packages meant for it.')}</small>
                </div>
              </Show>
            </form>
          </Modal>
        )}
      </Show>
    </>
  )
}
