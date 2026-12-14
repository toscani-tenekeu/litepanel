import { For, onMount, Show } from 'solid-js'
import { createMutable } from 'solid-js/store'
import { useNavigate, useSearchParams } from '@solidjs/router'
import Icon from '../components/Icon'
import Modal from '../components/Modal'
import Overview from '../components/layout/Overview'
import BrandIcon from '../components/BrandIcon'
import Meter from '../components/Meter'
import { session, get, post, del, attempt } from '../api'
import { t } from '../i18n'

export default function Domains() {
  const navigate = useNavigate()
  const [query] = useSearchParams()
  const manager = () => session.user?.role !== 'user'
  const s = createMutable({
    list: [] as any[],
    users: [] as any[],
    q: '',
    show: false,
    adding: false,
    form: { kind: 'domain', name: '', parent_id: null as number | null, user_id: null as number | null },
    // For an account: certificates and what runs on each domain, from the addons it has.
    certs: {} as Record<string, string>,
    runs: {} as Record<string, { logo: string; text: string }>,
    ov: null as any,
    // Removing asks what goes with it: the site's files and the mail stay unless ticked.
    removing: null as { d: any; files: boolean; mail: boolean; busy: boolean } | null,
  })
  const hasPage = (addon: string, id: string) => session.pages.some((p: any) => p.addon === addon && p.id === id)

  async function load() {
    s.list = await get('/domains')
    if (manager()) s.users = (await get('/accounts?role=user')).filter((u: any) => u.status === 'active')
    else {
      const quiet = (p: Promise<any>) => p.catch(() => [])
      const [ssl, apps, node, py, o] = await Promise.all([
        hasPage('ssl', 'certs') ? quiet(get('/pages/ssl/certs')) : [],
        hasPage('apps', 'apps') ? quiet(get('/pages/apps/apps')) : [],
        hasPage('runtimes', 'node') ? quiet(get('/pages/runtimes/node')) : [],
        hasPage('runtimes', 'python') ? quiet(get('/pages/runtimes/python')) : [],
        get('/overview').catch(() => null),
      ])
      s.certs = Object.fromEntries((ssl || []).map((c: any) => [c.domain, c.status]))
      const r: Record<string, { logo: string; text: string }> = {}
      for (const a of apps || []) r[a.id] = { logo: String(a.app || '').toLowerCase(), text: `${a.app} ${a.version || ''}`.trim() }
      for (const a of [...(node || []), ...(py || [])]) r[a.domain] = { logo: String(a.runtime).startsWith('Python') ? 'python' : 'nodedotjs', text: a.runtime }
      s.runs = r
      s.ov = o
    }
  }
  const visit = (d: any) => window.open(`${s.certs[d.name] === 'Active' ? 'https' : 'http'}://${d.name}/`, '_blank', 'noopener')
  const count = (k: string) => s.list.filter((d) => d.kind === k).length
  const certCount = (st: string) => Object.values(s.certs).filter((x) => x === st).length
  // ?new=1 (from search): open the form at once.
  onMount(async () => {
    await load()
    if (query.new) open()
  })

  const rows = () => {
    const q = s.q.toLowerCase()
    return s.list.filter((d) => !q || d.name.includes(q) || d.owner.includes(q))
  }
  const owner = () => (manager() ? s.form.user_id : session.user?.id)
  const parents = () => s.list.filter((d) => d.kind === 'domain' && d.user_id === owner())

  function open() {
    s.form = { kind: 'domain', name: '', parent_id: null, user_id: Number(query.user) || (s.users[0]?.id ?? null) }
    s.show = true
  }

  async function create(e: Event) {
    e.preventDefault()
    const f = { ...s.form }
    const body: any = { kind: f.kind, name: f.name }
    if (f.kind !== 'domain') body.parent_id = f.parent_id
    if (manager()) body.user_id = f.user_id
    s.adding = true
    const okd = await attempt(() => post('/domains', body), 'Domain added')
    s.adding = false
    if (okd) {
      s.show = false
      navigate(`/domains/${f.kind === 'subdomain' ? `${f.name}.${s.list.find((p) => p.id === f.parent_id)?.name}` : f.name}`)
    }
  }

  async function confirmRemove() {
    const r = s.removing
    if (!r) return
    r.busy = true
    const q = `?files=${r.files ? 'true' : 'false'}&mail=${r.mail ? 'true' : 'false'}`
    if (await attempt(() => del(`/domains/${r.d.id}${q}`), 'Domain removed')) {
      s.removing = null
      load()
    } else if (s.removing) s.removing.busy = false
  }

  const AddBtn = () => <button class="btn primary" onClick={open}><Icon name="plus" />{t('Add domain')}</button>
  const Row = (p: { label: string; value: unknown }) => <div class="rail-row"><span>{t(p.label)}</span><span>{p.value as any}</span></div>

  return (
    <>
      <div class="page-head">
        <div><h1>{t('Domains')}</h1><p>{t('Every website name: open one to manage its site, certificate, email and DNS.')}</p></div>
      </div>

      <Overview rail={<>
        <div class="rail-sec">
          <AddBtn />
          <input value={s.q} onInput={(e) => (s.q = e.currentTarget.value)} class="search" placeholder={t('Search domains')} />
        </div>
        <div class="rail-sec">
          <h3>{t('Domains')}</h3>
          <Show when={!manager() && s.ov?.package} fallback={<>
            <Row label="Domains" value={count('domain')} />
            <Row label="Subdomains" value={count('subdomain')} />
            <Row label="Domain aliases" value={count('alias')} />
          </>}>
            {(pk) => (
              <>
                <div class="rail-meter"><div class="spread"><span>{t('Domains')}</span><span>{count('domain')} / {pk().domains || t('Unlimited')}</span></div><Meter used={count('domain')} total={pk().domains || 0} /></div>
                <div class="rail-meter"><div class="spread"><span>{t('Subdomains')}</span><span>{count('subdomain')} / {pk().subdomains || t('Unlimited')}</span></div><Meter used={count('subdomain')} total={pk().subdomains || 0} /></div>
                <Row label="Domain aliases" value={`${count('alias')} / ${pk().aliases || t('Unlimited')}`} />
              </>
            )}
          </Show>
        </div>
        <Show when={!manager() && Object.keys(s.certs).length}>
          <div class="rail-sec">
            <h3>HTTPS</h3>
            <div class="rail-row"><span><span class="dh-dot ok inline" /> {t('Secure')}</span><span>{certCount('Active')}</span></div>
            <div class="rail-row"><span><span class="dh-dot warn inline" /> {t('Not secure yet')}</span><span>{s.list.length - certCount('Active')}</span></div>
          </div>
        </Show>
      </>}>
        <div class="dom-grid">
          <For each={rows()}>
            {(d) => (
              <a href={`/domains/${d.name}`} class="dom-card">
                <div class="spread ai-start">
                  <div style={{ 'min-width': 0 }}>
                    <div class="dom-name"><Show when={!manager()}><span class={`dh-dot inline ${s.certs[d.name] === 'Active' ? 'ok' : 'warn'}`} title={s.certs[d.name] === 'Active' ? 'HTTPS' : t('Not secure yet')} /></Show>{d.name}</div>
                    <div class="muted small">{t(d.kind)}{d.parent ? ` · ${t('of {0}', [d.parent])}` : ''}{manager() ? ` · ${d.owner}` : ''}</div>
                  </div>
                  <div class="row nowrap" style={{ gap: '2px' }}>
                    <button class="btn sm icon ghost" title={t('Open the site')} aria-label={t('Open the site')} onClick={(e) => { e.preventDefault(); e.stopPropagation(); visit(d) }}><Icon name="external" size={15} /></button>
                    <button class="btn sm icon ghost danger" title={t('Remove')} onClick={(e) => { e.preventDefault(); e.stopPropagation(); s.removing = { d, files: false, mail: false, busy: false } }}><Icon name="trash" size={15} /></button>
                  </div>
                </div>
                <Show when={!manager()}>
                  <div class="dom-runs">
                    <Show when={s.runs[d.name]} fallback={<><Icon name="folder" size={15} color="#d69e00" /><span class="muted">{t('Your own files')}</span></>}>
                      {(r) => <><BrandIcon name={r().logo} size={16} /><span>{r().text}</span></>}
                    </Show>
                  </div>
                </Show>
              </a>
            )}
          </For>
        </div>
        <Show when={!rows().length}>
          <div class="empty">
            <Show when={s.list.length} fallback={<>{t('No domains yet.')}<div class="mt-3"><AddBtn /></div></>}>{t('No domain matches your search.')}</Show>
          </div>
        </Show>
      </Overview>

      <Show when={s.removing}>
        {(r) => (
          <Modal title={t('Remove {0}', [r().d.name])} onClose={() => (s.removing = null)} foot={<>
            <button class="btn" onClick={() => (s.removing = null)}>{t('Cancel')}</button>
            <button class="btn danger solid" disabled={r().busy} onClick={confirmRemove}><Show when={r().busy}><span class="spin" /></Show>{t('Remove')}</button>
          </>}>
            <div class="form">
              <p class="m0">{t('The domain stops answering: its site, certificate and DNS zone are removed.')}{r().d.kind === 'domain' ? ' ' + t('Its subdomains and aliases are removed too.') : ''}</p>
              <label class="check"><input type="checkbox" checked={r().files} onChange={(e) => (r().files = e.currentTarget.checked)} /><span><b>{t('Also delete the site files')}</b><small>{t('Its folder in sites/. Unticked, the files stay in the home folder.')}</small></span></label>
              <label class="check"><input type="checkbox" checked={r().mail} onChange={(e) => (r().mail = e.currentTarget.checked)} /><span><b>{t('Also delete the email')}</b><small>{t('Every mailbox of this domain and the messages in it. Unticked, the messages stay in ~/mail.')}</small></span></label>
              <Show when={r().files || r().mail}><p class="error-text m0">{t('This cannot be undone.')}</p></Show>
            </div>
          </Modal>
        )}
      </Show>

      <Show when={s.show}>
        <Modal title={t('Add domain')} onClose={() => (s.show = false)} foot={<>
          <button class="btn" onClick={() => (s.show = false)}>{t('Cancel')}</button>
          <button class="btn primary" form="dom" disabled={s.adding}><Show when={s.adding}><span class="spin" /></Show>{t('Add')}</button>
        </>}>
          <form id="dom" class="form" onSubmit={create}>
            <Show when={manager()}>
              <label class="field"><span>{t('Account')}</span>
                <select required onChange={(e) => { s.form.user_id = Number(e.currentTarget.value); s.form.parent_id = null }}>
                  <option value="" disabled hidden selected={s.form.user_id == null} />
                  <For each={s.users}>{(u) => <option value={u.id} selected={s.form.user_id === u.id}>{u.username}</option>}</For>
                </select>
                <Show when={!s.users.length}><small>{t('Create a user account first.')}</small></Show>
              </label>
            </Show>
            <label class="field"><span>{t('Type')}</span>
              <select onChange={(e) => (s.form.kind = e.currentTarget.value)}>
                <option value="domain" selected={s.form.kind === 'domain'}>{t('Domain')}</option>
                <option value="subdomain" selected={s.form.kind === 'subdomain'}>{t('Subdomain')}</option>
                <option value="alias" selected={s.form.kind === 'alias'}>{t('Alias (another name for a domain)')}</option>
              </select>
            </label>
            <Show when={s.form.kind !== 'domain'}>
              <label class="field"><span>{s.form.kind === 'alias' ? t('Alias of') : t('Parent domain')}</span>
                <select required onChange={(e) => (s.form.parent_id = Number(e.currentTarget.value))}>
                  <option value="" disabled hidden selected={s.form.parent_id == null} />
                  <For each={parents()}>{(p) => <option value={p.id} selected={s.form.parent_id === p.id}>{p.name}</option>}</For>
                </select>
                <Show when={!parents().length}><small>{t('Add a domain first.')}</small></Show>
              </label>
            </Show>
            <label class="field"><span>{s.form.kind === 'subdomain' ? t('Subdomain') : t('Domain name')}</span>
              <input value={s.form.name} onInput={(e) => (s.form.name = e.currentTarget.value)} required placeholder={s.form.kind === 'subdomain' ? 'blog' : 'example.com'} autocomplete="off" />
              <Show when={s.form.kind === 'subdomain' && s.form.parent_id}><small>Becomes {s.form.name || 'blog'}.{parents().find((p) => p.id === s.form.parent_id)?.name}</small></Show>
            </label>
          </form>
        </Modal>
      </Show>
    </>
  )
}
