import { createSignal, For, Match, onCleanup, onMount, Show, Switch } from 'solid-js'
import { createMutable } from 'solid-js/store'
import Icon from '../components/Icon'
import Modal from '../components/Modal'
import Logo from '../components/Logo'
import { get, post, attempt, confirmAction, ago, toast, session, waitTask, newer } from '../api'
import { t } from '../i18n'

export default function Updates() {
  const s = createMutable({
    data: null as any,
    task: null as any,
    review: false,
    understood: false,
    password: '',
    // litePanel itself: latest version, update, rollback (two versions kept).
    panel: null as any,
    panelAsk: null as { mode: 'update' | 'rollback'; version: string } | null,
    panelPw: '',
    switching: '',
    // Addons: updates come from the catalog an addon was installed from (same logic as the Addons page).
    addons: [] as any[],
    catalog: [] as any[],
    addonBusy: '',
  })
  const [picked, setPicked] = createSignal<Set<string>>(new Set())
  let timer = 0
  // System updates come with their addon; litePanel's own update is always here.
  const sysOk = () => !!session.file_tools?.includes('panel:updates')

  const pkgs = (): any[] => s.data?.packages || []
  const safe = () => pkgs().filter((p) => !p.risk && p.level !== 'blocked')
  const risky = () => pkgs().filter((p) => p.risk && p.level !== 'blocked')
  // Too dangerous to do from the panel: shown with the reason, never selectable.
  const blocked = () => pkgs().filter((p) => p.level === 'blocked')

  async function loadPanel() {
    try {
      s.panel = await get('/panel/version')
    } catch {
      s.panel = { error: true }
    }
  }
  async function switchPanel(e: Event) {
    e.preventDefault()
    const a = s.panelAsk
    if (!a) return
    try {
      const r = await post(a.mode === 'update' ? '/panel/update' : '/panel/rollback', { version: a.version, password: s.panelPw })
      s.panelAsk = null
      s.panelPw = ''
      s.switching = r.to
      // The panel restarts; wait until it answers with the new version, then reload.
      const until = Date.now() + 180000
      const poll = async () => {
        try {
          const h = await fetch('/api/health').then((x) => x.json())
          if (h.version === r.to) return location.reload()
        } catch {}
        if (Date.now() < until) setTimeout(poll, 2000)
        else {
          s.switching = ''
          toast('The panel did not come back with the new version. Check /var/log/litepanel-update.log on the server.', 'error')
        }
      }
      setTimeout(poll, 3000)
    } catch (e: any) {
      toast(e.message, 'error')
    }
  }

  async function loadAddons() {
    try {
      s.addons = await get('/addons')
      s.catalog = (await get('/addons/catalog')).addons || []
    } catch {}
  }
  const addonUpdates = () => {
    const by = Object.fromEntries(s.addons.map((a) => [a.id, a]))
    return s.catalog.filter((c) => by[c.id] && by[c.id].registry === c.registry && newer(c.version, by[c.id].version)).map((c) => ({ ...c, from: by[c.id].version }))
  }
  async function installAddon(a: any): Promise<boolean> {
    s.addonBusy = a.id
    let r: any
    if (!(await attempt(async () => (r = await post(`/addons/${a.id}/install`, { registry: a.registry }))))) {
      s.addonBusy = ''
      return false
    }
    const job = await waitTask(r.task)
    s.addonBusy = ''
    if (job.status === 'done') {
      toast(t('{0} is installed', [a.name]))
      return true
    }
    s.task = job
    return false
  }
  async function updateAddon(a: any) {
    if (await installAddon(a)) await loadAddons()
  }
  async function updateAllAddons() {
    const todo = addonUpdates()
    if (!(await confirmAction('Update all', t('Update {0}? They are installed one after the other.', [todo.map((a) => a.name).join(', ')]), 'Update all', false))) return
    for (const a of todo) if (!(await installAddon(a))) break
    await loadAddons()
  }
  const panelState = () => (s.panel?.newer || addonUpdates().length ? 'update' : 'ok')
  const serverState = () => {
    if (!s.data) return 'none'
    if (s.data.reboot_required || risky().length || blocked().length) return 'attn'
    return safe().length ? 'update' : 'ok'
  }
  const pickedRisky = () => risky().filter((p) => picked().has(p.name))
  const running = () => s.task?.status === 'running'

  async function load() {
    if (!sysOk()) return
    s.data = await get('/updates')
    // Safe updates are selected; risky ones wait for the admin.
    setPicked(new Set(safe().map((p) => p.name as string)))
  }
  onMount(() => {
    loadPanel()
    loadAddons()
    load()
  })
  onCleanup(() => clearTimeout(timer))

  function toggle(name: string) {
    const n = new Set(picked())
    n.has(name) ? n.delete(name) : n.add(name)
    setPicked(n)
  }
  const pickAll = (list: any[], on: boolean) => {
    const n = new Set(picked())
    for (const p of list) on ? n.add(p.name) : n.delete(p.name)
    setPicked(n)
  }

  async function follow(id: number) {
    s.task = await get(`/tasks/${id}`)
    if (s.task.status === 'running') {
      timer = window.setTimeout(() => follow(id), 2000)
    } else {
      toast(s.task.status === 'done' ? s.task.title + ': done' : s.task.title + ' failed', s.task.status === 'done' ? 'ok' : 'error')
      load()
    }
  }
  async function start(path: string, body: unknown = {}) {
    let r: any
    if (await attempt(async () => (r = await post(path, body)))) follow(r.task)
  }

  function install() {
    if (!picked().size) return
    if (pickedRisky().length) {
      s.understood = false
      s.review = true
      return
    }
    start('/updates/apply', { packages: [...picked()] })
  }
  function installAnyway() {
    s.review = false
    start('/updates/apply', { packages: [...picked()], confirm_risky: true, password: s.password })
    s.password = ''
  }
  async function reboot() {
    if (await confirmAction('Reboot server', 'Reboot the server now? Every site and service is down until it starts again.', 'Reboot')) attempt(() => post('/reboot'), 'The server is rebooting')
  }

  const Check = (p: { name: string }) => (
    <td class="w-check"><input type="checkbox" checked={picked().has(p.name)} onClick={(e) => { e.stopPropagation(); toggle(p.name) }} /></td>
  )

  return (
    <>
      <div class="page-head">
        <div><h1>{t('Updates')}</h1><p>{t('Keep litePanel and the server up to date. Safe updates come first.')}</p></div>
      </div>

      <div class="stack">
        <Switch>
          <Match when={running()}><div class="note row"><span class="spin" />{t('{0}... this can take a few minutes.', [s.task.title])}</div></Match>
          <Match when={s.task?.status === 'failed'}><div class="note bad"><b>{t('{0} failed.', [s.task.title])}</b><pre class="mt-2">{s.task.log}</pre></div></Match>
        </Switch>
        <Show when={s.switching}><div class="note warn row"><span class="spin" />{t('Switching litePanel to {0}. The panel restarts; this page reloads by itself.', [s.switching])}</div></Show>

        <section class="card flush upd-sec">
          <div class="upd-head">
            <span class="upd-mark"><Logo size={26} /></span>
            <div class="upd-title">
              <h2 class="m0">{t('litePanel')}</h2>
              <div class="small muted row"><span class={`dot ${panelState() === 'ok' ? 'ok' : 'warn'}`} />{panelState() === 'ok' ? t('Up to date') : t('Update available')}</div>
            </div>
            <div class="row">
              <Show when={s.panel?.rollback?.length}>
                <select class="rollback-pick" onChange={(e) => { const v = e.currentTarget.value; if (v) s.panelAsk = { mode: 'rollback', version: v }; e.currentTarget.value = '' }}>
                  <option value="">{t('Roll back to…')}</option>
                  <For each={s.panel.rollback}>{(v: string) => <option value={v}>{v}</option>}</For>
                </select>
              </Show>
              <button class="btn" onClick={() => { loadPanel(); loadAddons() }}><Icon name="refresh" size={15} />{t('Check')}</button>
            </div>
          </div>
          <div class="table-wrap">
            <table>
              <tbody>
                <tr>
                  <td><b>{t('Panel')}</b>
                    <Switch>
                      <Match when={s.panel?.error}><div class="small muted">{t('Could not check for a new version.')}</div></Match>
                      <Match when={s.panel?.major && s.panel?.newer}><div class="small c-warn">{t('This is a new major version. Read what changed before updating.')}</div></Match>
                    </Switch>
                  </td>
                  <td class="mono small"><Show when={s.panel?.newer} fallback={s.panel?.current || '…'}><span class="muted">{s.panel.current}</span> &rarr; {s.panel.latest}</Show></td>
                  <td class="small"><Show when={s.panel?.newer}><a href={`https://github.com/toscani-tenekeu/litepanel/releases/tag/v${s.panel.latest}`} target="_blank" rel="noopener">{t('What changed')}</a></Show></td>
                  <td class="right"><Show when={s.panel?.newer}><button class="btn primary sm" disabled={!!s.switching} onClick={() => (s.panelAsk = { mode: 'update', version: s.panel.latest })}><Icon name="download" size={15} />{t('Update litePanel')}</button></Show></td>
                </tr>
                <For each={addonUpdates()}>
                  {(a) => (
                    <tr>
                      <td><b>{a.name}</b><div class="small muted">{t('Addon')}</div></td>
                      <td class="mono small"><span class="muted">{a.from}</span> &rarr; {a.version}</td>
                      <td />
                      <td class="right"><button class="btn sm" disabled={!!s.addonBusy} onClick={() => updateAddon(a)}><Show when={s.addonBusy === a.id} fallback={<Icon name="download" size={15} />}><span class="spin" /></Show>{t('Update')}</button></td>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
          </div>
          <Show when={addonUpdates().length > 1}><div class="upd-foot"><button class="btn" disabled={!!s.addonBusy} onClick={updateAllAddons}><Icon name="download" size={15} />{t('Update all addons ({0})', [addonUpdates().length])}</button></div></Show>
        </section>

        <section class="card flush upd-sec">
          <div class="upd-head">
            <span class="upd-mark"><Icon name="server" size={22} /></span>
            <div class="upd-title">
              <h2 class="m0">{t('Server')}</h2>
              <div class="small muted row">
                <Show when={sysOk() && s.data} fallback={<><span class="dot" />{t('Not checked yet')}</>}>
                  <span class={`dot ${serverState() === 'ok' ? 'ok' : serverState() === 'attn' ? 'bad' : 'warn'}`} />{serverState() === 'ok' ? t('Up to date') : serverState() === 'attn' ? t('Needs attention') : t('Update available')}
                </Show>
                <Show when={s.data}><span>&middot;</span>{t('Checked {0}.', [ago(s.data.checked_at)])}</Show>
              </div>
            </div>
            <Show when={sysOk()}>
              <div class="row">
                <button class="btn" disabled={running()} onClick={() => start('/updates/check')}><Icon name="refresh" />{t('Check now')}</button>
                <Show when={pickedRisky().length}><button class="btn" disabled={running()} onClick={install}><Icon name="download" />{t('Install selected ({0})', [picked().size])}</button></Show>
                <Show when={safe().length}><button class="btn primary" disabled={running()} onClick={() => start('/updates/apply', { packages: safe().map((p) => p.name) })}><Show when={running()} fallback={<Icon name="download" />}><span class="spin" /></Show>{t('Update all safe ({0})', [safe().length])}</button></Show>
              </div>
            </Show>
          </div>

          <Show when={s.data?.reboot_required}><div class="note warn spread upd-note"><span>{t('A reboot is needed to finish installing updates.')}</span><button class="btn sm" onClick={reboot}><Icon name="power" size={15} />{t('Reboot')}</button></div></Show>
          <Show when={s.data?.repo_changes?.length}>
            <div class="note warn upd-note">
              <b>{t('A package source changed.')}</b> {t('This often means it was moved or is no longer maintained. Check that you still trust it.')}
              <ul class="m0 mt-2 list-pad"><For each={s.data.repo_changes}>{(c: string) => <li class="small">{c}</li>}</For></ul>
            </div>
          </Show>

          <Switch>
            <Match when={!sysOk()}><div class="empty">{t('System package updates need the System updates addon.')} <a href="/addons">{t('Open the catalog')}</a></div></Match>
            <Match when={!s.data}><div class="empty">{t('Press Check now to look for updates.')}</div></Match>
            <Match when={!s.data.packages.length}><div class="empty">{t('Everything is up to date. Checked {0}.', [ago(s.data.checked_at)])}</div></Match>
            <Match when={true}>
              <Show when={safe().length}>
                <div class="upd-group">
                  <div class="card-head">
                    <div><h3 class="m0">{t('Safe updates ({0})', [safe().length])}</h3><div class="muted small">{t('Routine updates. No restart needed.')}</div></div>
                    <button class="btn sm ghost" onClick={() => pickAll(safe(), safe().some((p) => !picked().has(p.name)))}>{safe().some((p) => !picked().has(p.name)) ? t('Select all') : t('Clear')}</button>
                  </div>
                  <div class="table-wrap">
                    <table>
                      <thead><tr><th /><th>{t('Package')}</th><th>{t('Installed')}</th><th>{t('New version')}</th></tr></thead>
                      <tbody>
                        <For each={safe()}>
                          {(p) => (
                            <tr class="pointer" onClick={() => toggle(p.name)}>
                              <Check name={p.name} />
                              <td class="mono">{p.name}</td>
                              <td class="muted mono small">{p.from || '-'}</td>
                              <td class="mono small">{p.version}</td>
                            </tr>
                          )}
                        </For>
                      </tbody>
                    </table>
                  </div>
                </div>
              </Show>

              <Show when={risky().length}>
                <div class="upd-group">
                  <div class="card-head">
                    <div><h3 class="m0">{t('Needs your attention ({0})', [risky().length])}</h3><div class="muted small">{t('Not selected by default. Install these when you can deal with a restart or a problem.')}</div></div>
                    <button class="btn sm ghost" onClick={() => pickAll(risky(), pickedRisky().length < risky().length)}>{pickedRisky().length < risky().length ? t('Select all') : t('Clear')}</button>
                  </div>
                  <div class="table-wrap">
                    <table>
                      <tbody>
                        <For each={risky()}>
                          {(p) => (
                            <tr class="pointer" onClick={() => toggle(p.name)}>
                              <Check name={p.name} />
                              <td><b class="mono">{p.name}</b><div class="small c-warn">{t(p.risk)}</div></td>
                              <td class="muted mono small">{p.from || ''}</td>
                              <td class="mono small">{p.version}</td>
                            </tr>
                          )}
                        </For>
                      </tbody>
                    </table>
                  </div>
                </div>
              </Show>

              <Show when={blocked().length}>
                <div class="upd-group">
                  <div class="card-head">
                    <div><h3 class="m0">{t('Blocked ({0})', [blocked().length])}</h3><div class="muted small">{t('Too risky to install from the panel. Each one says why and what to do instead.')}</div></div>
                  </div>
                  <div class="table-wrap">
                    <table>
                      <tbody>
                        <For each={blocked()}>
                          {(p) => (
                            <tr>
                              <td class="w-check"><Icon name="lock" size={16} /></td>
                              <td><b class="mono">{p.name}</b><div class="small c-bad">{t(p.blocked)}</div></td>
                              <td class="muted mono small">{p.from || ''}</td>
                              <td class="mono small">{p.version}</td>
                            </tr>
                          )}
                        </For>
                      </tbody>
                    </table>
                  </div>
                </div>
              </Show>
            </Match>
          </Switch>
          <div class="upd-foot"><button class="btn ghost" onClick={reboot}><Icon name="power" />{t('Reboot server')}</button></div>
        </section>
      </div>

      <Show when={s.review}>
        <Modal title={t('Install risky updates?')} onClose={() => (s.review = false)} foot={<>
          <button class="btn" onClick={() => (s.review = false)}>{t('Cancel')}</button>
          <button class="btn danger solid" disabled={!s.understood || !s.password} onClick={installAnyway}>{t('Install anyway')}</button>
        </>}>
          <div class="stack">
            <p class="m0">{t(pickedRisky().length === 1 ? 'You selected {0} update that can restart services or cut off access:' : 'You selected {0} updates that can restart services or cut off access:', [pickedRisky().length])}</p>
            <div class="note warn">
              <For each={pickedRisky()}>{(p) => <div style={{ 'margin-bottom': '6px' }}><b class="mono">{p.name}</b><div class="small">{t(p.risk)}</div></div>}</For>
            </div>
            <p class="muted small m0">{t("Make sure you have a backup or snapshot, and a way to reach the server if SSH stops working (for example your provider's console).")}</p>
            <label class="check"><input type="checkbox" checked={s.understood} onChange={(e) => (s.understood = e.currentTarget.checked)} />{t('I understand the risk and want to continue')}</label>
            <label class="field"><span>{t('Your password, to confirm')}</span><input value={s.password} onInput={(e) => (s.password = e.currentTarget.value)} type="password" autocomplete="current-password" /></label>
          </div>
        </Modal>
      </Show>

      <Show when={s.panelAsk}>
        {(a) => (
          <Modal title={a().mode === 'update' ? t('Update litePanel to {0}?', [a().version]) : t('Roll back litePanel to {0}?', [a().version])} onClose={() => (s.panelAsk = null)} foot={<>
            <button class="btn" onClick={() => (s.panelAsk = null)}>{t('Cancel')}</button>
            <button class="btn primary" form="pw" disabled={!s.panelPw}>{a().mode === 'update' ? t('Update') : t('Roll back')}</button>
          </>}>
            <form id="pw" class="form" onSubmit={switchPanel}>
              <p class="m0">{a().mode === 'update' ? t('The panel downloads the new version, checks it, keeps the current one for a rollback, and restarts (a few seconds). Accounts, sites and addons are not touched.') : t('The panel goes back to {0} and restarts. The version running now is kept, so you can come back to it.', [a().version])}</p>
              <label class="field"><span>{t('Your password, to confirm')}</span><input value={s.panelPw} onInput={(e) => (s.panelPw = e.currentTarget.value)} type="password" autocomplete="current-password" autofocus required /></label>
            </form>
          </Modal>
        )}
      </Show>
    </>
  )
}
