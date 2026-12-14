import { For, Match, onMount, Show, Switch } from 'solid-js'
import { createMutable } from 'solid-js/store'
import { useNavigate } from '@solidjs/router'
import Icon from '../components/Icon'
import Modal from '../components/Modal'
import FeatureIcon from '../components/FeatureIcon'
import { get, post, del, attempt, toast, waitTask, newer, confirmAction, inUrl } from '../api'
import { thumb } from '../theme'
import { learn, t } from '../i18n'
void thumb

// An addon's mark: its product logo, else a coloured icon for its kind.
const KIND: Record<string, [string, string]> = {
  Web: ['globe', '#1d8cd8'], Mail: ['mail', '#e8751a'], Databases: ['database', '#0f9d9a'], Files: ['folder', '#d69e00'],
  Backups: ['archive', '#1d8cd8'], Security: ['shield', '#d73a49'], Monitoring: ['dashboard', '#1d8cd8'], Containers: ['server', '#6e7781'],
  Server: ['server', '#1f9d55'], Billing: ['package', '#8250df'],
}
const markOf = (a: any) => ({ logo: a.logo, icon: KIND[a.category]?.[0] || 'puzzle', color: KIND[a.category]?.[1] || '#8250df' })
const size = (n: number) => (n > 1024 ? (n / 1024).toFixed(0) + ' KB' : n + ' B')
// Official addons say so in quiet text; others show their publisher.
const by = (a: any) => a.publisher || (a.official || a.registry === 'official' ? 'litePanel' : '')

export default function Addons() {
  const navigate = useNavigate()
  const [tab, setTab] = inUrl('tab', 'installed', ['installed', 'catalog', 'catalogs'])
  const s = createMutable({
    installed: [] as any[],
    catalog: null as any[] | null,
    catalogError: '',
    catalogProblems: [] as any[],
    registries: [] as any[],
    newReg: { name: '', url: '', key: '' },
    addingReg: false,
    loadingCatalog: false,
    confirm: null as any,
    busy: '',
    log: null as { title: string; text: string } | null,
  })

  async function loadInstalled() {
    s.installed = await get('/addons')
    learn(s.installed)
  }
  async function loadCatalog() {
    s.loadingCatalog = true
    s.catalogError = ''
    try {
      const r = await get('/addons/catalog')
      s.catalog = r.addons || []
      s.catalogProblems = r.errors || []
      learn(s.catalog!)
    } catch (e: any) {
      s.catalogError = e.message
    } finally {
      s.loadingCatalog = false
    }
  }
  const loadRegistries = async () => (s.registries = await get('/addons/registries'))

  onMount(async () => {
    await loadInstalled()
    loadCatalog()
    loadRegistries()
  })

  async function addRegistry(e: Event) {
    e.preventDefault()
    s.addingReg = true
    let r: any
    const ok = await attempt(async () => (r = await post('/addons/registries', { ...s.newReg })))
    s.addingReg = false
    if (!ok) return
    toast(t('Source added: {0} addons', [r.addons]))
    s.newReg = { name: '', url: '', key: '' }
    await loadRegistries()
    loadCatalog()
  }
  async function removeRegistry(r: any) {
    const text = r.installed.length ? t('Its addons stay installed ({0}) but get no more updates.', [r.installed.join(', ')]) : t('Its addons disappear from the catalog.')
    if (!(await confirmAction(t('Remove {0}?', [r.name]), text, 'Remove'))) return
    if (await attempt(() => del(`/addons/registries/${r.id}`), 'Source removed')) {
      await loadRegistries()
      loadCatalog()
    }
  }

  const byId = (): Record<string, any> => Object.fromEntries(s.installed.map((a) => [a.id, a]))
  const missing = (a: any) => (a.requires || []).filter((r: string) => !byId()[r])
  const nameOf = (id: string) => (s.catalog || []).find((c) => c.id === id)?.name || id
  // An installed addon only takes updates from the catalog it came from.
  const sameSource = (c: any) => byId()[c.id] && byId()[c.id].registry === c.registry
  const updates = () => (s.catalog || []).filter((c) => sameSource(c) && newer(c.version, byId()[c.id].version))
  const updateFor = (a: any) => updates().find((c) => c.id === a.id)

  async function install(a: any): Promise<boolean> {
    s.confirm = null
    s.busy = a.id
    let r: any
    if (!(await attempt(async () => (r = await post(`/addons/${a.id}/install`, { registry: a.registry }))))) {
      s.busy = ''
      return false
    }
    const job = await waitTask(r.task)
    s.busy = ''
    if (job.status === 'done') {
      toast(t('{0} is installed', [a.name]))
      await loadInstalled()
      return true
    }
    s.log = { title: t('{0} was not installed', [a.name]), text: job.log }
    return false
  }
  // Updates one at a time; the first that fails stops the queue and shows its log.
  async function updateAll() {
    const todo = updates()
    if (!(await confirmAction('Update all', t('Update {0}? They are installed one after the other.', [todo.map((a) => a.name).join(', ')]), 'Update all', false))) return
    for (const a of todo) if (!(await install(a))) return
  }

  const Head = (p: { a: any; extra?: string }) => (
    <div class="row"><FeatureIcon look={markOf(p.a)} size={28} /><div><b>{t(p.a.name)}</b><div class="muted small">{p.a.version}{by(p.a) ? ` · ${t('by {0}', [by(p.a)])}` : p.a.category ? ` · ${t(p.a.category)}` : ''}{p.extra ? ` · ${p.extra}` : ''}</div></div></div>
  )
  const Spin = (p: { id: string; icon?: string }) => <Show when={s.busy === p.id} fallback={p.icon ? <Icon name={p.icon} size={15} /> : null}><span class="spin" /></Show>

  return (
    <>
      <div class="page-head">
        <div><h1>{t('Addons')}</h1><p>{t('Everything beyond the core is an addon. Install only what this server needs.')}</p></div>
        <div class="row">
          <Show when={updates().length > 1}><button class="btn primary" disabled={!!s.busy} onClick={updateAll}><Icon name="download" />{t('Update all ({0})', [updates().length])}</button></Show>
          <button class="btn" onClick={() => { loadInstalled(); loadCatalog() }}><Icon name="refresh" />{t('Refresh')}</button>
        </div>
      </div>

      <div use:thumb class="tabs">
        <button classList={{ on: tab() === 'installed' }} onClick={() => setTab('installed')}>{t('Installed ({0})', [s.installed.length])}</button>
        <button classList={{ on: tab() === 'catalog' }} onClick={() => setTab('catalog')}>{t('Catalog')}<Show when={updates().length}><span> · {t(updates().length > 1 ? '{0} updates' : '{0} update', [updates().length])}</span></Show></button>
        <button classList={{ on: tab() === 'catalogs' }} onClick={() => setTab('catalogs')}>{t('Sources')} ({s.registries.length})</button>
      </div>

      <Switch>
        <Match when={tab() === 'installed'}>
          <Show when={s.installed.length} fallback={<div class="card empty">{t('No addons yet.')} <a href="#" onClick={(e) => { e.preventDefault(); setTab('catalog') }}>{t('Browse the catalog')}</a>.</div>}>
            <div class="grid g2">
              <For each={s.installed}>
                {(a) => (
                  <div class="card addon pointer" onClick={() => navigate(`/addons/${a.id}`)}>
                    <div class="spread">
                      <Head a={a} />
                      <span class={`badge ${a.enabled ? 'ok' : ''}`}>{a.enabled ? t('On') : t('Off')}</span>
                    </div>
                    <p class="muted m0 mt-3">{t(a.description)}</p>
                    <div class="row small mt-3">
                      <For each={a.services}>{(sv: any) => <span class="row" style={{ gap: '6px' }}><span class="dot" classList={{ ok: sv.active === 'active', bad: sv.active === 'failed' }} />{sv.unit}</span>}</For>
                      <Show when={updateFor(a)}><span class="badge brand">{t('Update available')}</span></Show>
                      <Show when={a.registry && a.registry !== 'official'}><span class="badge warn">{s.registries.find((r) => r.id === a.registry)?.name || a.registry}</span></Show>
                      <Show when={a.source === 'local'}><span class="badge">{t('Local')}</span></Show>
                    </div>
                  </div>
                )}
              </For>
            </div>
          </Show>
        </Match>

        <Match when={tab() === 'catalog'}>
          <For each={s.catalogProblems}>{(e) => <div class="note warn mb-3">{t('Could not read {0}: {1}', [e.name, t(e.error)])}</div>}</For>
          <Switch fallback={
            <div class="grid g2">
              <For each={s.catalog || []}>
                {(a) => (
                  <div class="card addon">
                    <div class="spread">
                      <Head a={a} extra={size(a.size)} />
                      <Switch fallback={<span class="badge warn">{t('Not for this system')}</span>}>
                        <Match when={byId()[a.id] && !sameSource(a)}><span class="badge">{t('Installed from another source')}</span></Match>
                        <Match when={byId()[a.id]}>
                          <Show when={newer(a.version, byId()[a.id].version)} fallback={<span class="badge ok">{t('Installed')}</span>}>
                            <button class="btn sm primary" disabled={!!s.busy} onClick={() => (s.confirm = a)}><Spin id={a.id} />{t('Update to {0}', [a.version])}</button>
                          </Show>
                        </Match>
                        <Match when={a.compatible}><button class="btn sm primary" disabled={!!s.busy} onClick={() => (s.confirm = a)}><Spin id={a.id} icon="download" />{t('Install')}</button></Match>
                      </Switch>
                    </div>
                    <p class="muted m0 mt-3">{t(a.description)}</p>
                    <Show when={!a.official}><p class="small m0 mt-2"><span class="badge warn">{t('From {0}', [a.registry_name])}</span></p></Show>
                    <Show when={a.requires?.length}><p class="small muted m0 mt-2">{t('Needs {0}', [a.requires.map(nameOf).join(', ')])}</p></Show>
                  </div>
                )}
              </For>
            </div>
          }>
            <Match when={s.loadingCatalog}><div class="card empty"><span class="spin" /> {t('Loading the catalog...')}</div></Match>
            <Match when={s.catalogError}><div class="note bad">{s.catalogError}</div></Match>
            <Match when={s.catalog && !s.catalog.length}><div class="card empty">{t('The catalog is empty.')}</div></Match>
          </Switch>
        </Match>

        <Match when={tab() === 'catalogs'}>
          <div class="card flush mb-4">
            <div class="table-wrap">
              <table>
                <thead><tr><th>{t('Name')}</th><th>{t('Address')}</th><th>{t('Signing key')}</th><th>{t('Installed')}</th><th /></tr></thead>
                <tbody>
                  <For each={s.registries}>
                    {(r) => (
                      <tr>
                        <td><b>{r.name}</b> <Show when={r.official}><span class="badge ok">{t('Official')}</span></Show></td>
                        <td class="mono small long">{r.url}</td>
                        <td class="mono small" title={r.keys.join(' ')}>{r.keys[0]?.slice(0, 16)}…</td>
                        <td>{r.installed.length}</td>
                        <td class="actions"><Show when={!r.official}><button class="btn sm" onClick={() => removeRegistry(r)}>{t('Remove')}</button></Show></td>
                      </tr>
                    )}
                  </For>
                </tbody>
              </table>
            </div>
          </div>
          <form class="card form maxw-form" onSubmit={addRegistry}>
            <b>{t('Add a source')}</b>
            <div class="note warn small">{t('Addons run as root. Only add sources from publishers you trust: litePanel does not review their addons.')}</div>
            <label class="field"><span>{t('Name')}</span><input value={s.newReg.name} onInput={(e) => (s.newReg.name = e.currentTarget.value)} required maxlength="60" placeholder={t('Example Hosting addons')} /></label>
            <label class="field"><span>{t('Address')}</span><input value={s.newReg.url} onInput={(e) => (s.newReg.url = e.currentTarget.value)} required type="url" pattern="https://.*" placeholder="https://example.com/litepanel-addons" />
              <small>{t('The folder that holds index.json and index.json.sig.')}</small></label>
            <label class="field"><span>{t('Signing key')}</span><input value={s.newReg.key} onInput={(e) => (s.newReg.key = e.currentTarget.value)} required class="mono" minlength="64" maxlength="64" pattern="[0-9a-fA-F]{64}" spellcheck={false} />
              <small>{t("The publisher's public key, 64 hexadecimal characters. The panel checks the signature before adding the source.")}</small></label>
            <div><button class="btn primary" disabled={s.addingReg}><Show when={s.addingReg}><span class="spin" /></Show>{t('Add source')}</button></div>
          </form>
        </Match>
      </Switch>

      <Show when={s.confirm}>
        {(c) => (
          <Modal title={t(byId()[c().id] ? 'Update {0}' : 'Install {0}', [t(c().name)])} onClose={() => (s.confirm = null)} foot={<>
            <button class="btn" onClick={() => (s.confirm = null)}>{t('Cancel')}</button>
            <button class="btn primary" onClick={() => install(c())}>{byId()[c().id] ? t('Update') : t('Install')}</button>
          </>}>
            <div class="stack">
              <p class="m0">{t(c().description)}</p>
              <Show when={c().permissions?.length}>
                <div>
                  <div class="small" style={{ 'font-weight': 600, 'margin-bottom': '6px' }}>{t('This addon will:')}</div>
                  <ul class="m0 list-pad"><For each={c().permissions}>{(p: string) => <li>{t(p)}</li>}</For></ul>
                </div>
              </Show>
              <Show when={missing(c()).length}><div class="note">{t('{0} will be installed first.', [missing(c()).map(nameOf).join(', ')])}</div></Show>
              <Show when={c().official} fallback={<div class="note bad small">{t('This addon comes from {0}, a source you added. litePanel did not review it, and it will run with full root access on this server.', [c().registry_name])}</div>}>
                <div class="note small">{t('Addons run with full root access on this server. This one comes from the signed litePanel registry{0}.', [c().author ? t(', by {0}', [c().author]) : ''])}</div>
              </Show>
            </div>
          </Modal>
        )}
      </Show>
      <Show when={s.log}>{(l) => <Modal title={l().title} wide onClose={() => (s.log = null)}><pre>{l().text}</pre></Modal>}</Show>
    </>
  )
}
