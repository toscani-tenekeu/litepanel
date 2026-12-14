import { For, Match, onMount, Show, Switch } from 'solid-js'
import { createMutable } from 'solid-js/store'
import { get, put, post, del, attempt, confirmAction, date, num } from '../api'
import { t } from '../i18n'

export default function Settings() {
  const s = createMutable({
    st: null as any,
    hostname: '',
    port: 0,
    domain: '',
    email: '',
    task: null as any,
    // What resellers may do on this server.
    policies: [] as any[],
  })

  async function load() {
    s.st = await get('/settings')
    s.policies = await get('/policies').catch(() => [])
    s.hostname = s.st.hostname
    s.port = s.st.port
    s.domain = s.st.tls.domain || ''
    s.email = s.st.tls.email || ''
  }
  onMount(load)

  async function savePolicies(e: Event) {
    e.preventDefault()
    const body = Object.fromEntries(s.policies.map((p) => [p.key, p.on]))
    await attempt(() => put('/policies', body), 'Saved')
  }
  async function saveHost(e: Event) {
    e.preventDefault()
    if (!(await confirmAction('Change hostname', t("Rename this server to {0}? Mail, the DNS addon's name server and webmail follow the new name; it must point to this server, or mail from here may be refused.", [s.hostname]), 'Rename'))) return
    attempt(() => put('/settings', { hostname: s.hostname }), 'Hostname changed')
  }
  async function savePort(e: Event) {
    e.preventDefault()
    if (!(await confirmAction('Change panel port', t('The panel restarts on port {0}. Make sure this port is reachable before you continue.', [s.port]), 'Change port'))) return
    if (await attempt(() => post('/settings/port', { port: s.port }))) {
      const url = `${location.protocol}//${location.hostname}:${s.port}/`
      setTimeout(() => (location.href = url), 2500)
    }
  }
  async function follow(id: number) {
    s.task = await get(`/tasks/${id}`)
    if (s.task.status === 'running') setTimeout(() => follow(id), 2000)
    else if (s.task.status === 'done') setTimeout(() => (location.href = `https://${s.domain}:${s.st.port}/`), 3000)
  }
  async function enableTls(e: Event) {
    e.preventDefault()
    if (!(await confirmAction('Turn on HTTPS', t("Get a Let's Encrypt certificate for {0}? It must point to this server and port 80 must be open. The panel then restarts on HTTPS.", [s.domain]), 'Turn on'))) return
    let r: any
    if (await attempt(async () => (r = await post('/settings/tls', { domain: s.domain, email: s.email })))) follow(r.task)
  }
  async function disableTls() {
    if (!(await confirmAction('Turn off HTTPS', 'The panel restarts on plain HTTP.', 'Turn off'))) return
    if (await attempt(() => del('/settings/tls'))) setTimeout(() => (location.href = `http://${location.hostname}:${s.st.port}/`), 2500)
  }

  return (
    <>
      <div class="page-head"><div><h1>{t('Settings')}</h1><p>{t('litePanel {0}', [s.st?.version])}</p></div></div>
      <Show when={s.st}>
        {(st) => (
          <div class="grid g2">
            <form class="card form" onSubmit={saveHost}>
              <h2>{t('Server hostname')}</h2>
              <label class="field"><span>{t('Hostname')}</span><input value={s.hostname} onInput={(e) => (s.hostname = e.currentTarget.value)} required /><small>{t('For example server1.example.com.')}</small></label>
              <div><button class="btn primary">{t('Save')}</button></div>
            </form>

            <form class="card form" onSubmit={savePort}>
              <h2>{t('Panel port')}</h2>
              <label class="field"><span>{t('Port')}</span><input value={s.port} onInput={(e) => (s.port = num(e.currentTarget.value))} type="number" min="1024" max="65535" required />
                <small>{t('The firewall and ufw/firewalld are updated for you.')}</small></label>
              <div><button class="btn primary" disabled={s.port === st().port}>{t('Change port')}</button></div>
            </form>

            <form class="card form" onSubmit={enableTls} style={{ 'grid-column': '1 / -1' }}>
              <div class="spread">
                <h2 class="m0">{t('HTTPS for the panel')}</h2>
                <span class={`badge ${st().tls.active ? 'ok' : ''}`}>{st().tls.active ? t('On') : t('Off')}</span>
              </div>
              <p class="muted m0">{t("A free Let's Encrypt certificate. The domain must point to this server and port 80 must be free and reachable while it is issued. It renews by itself.")}</p>
              <div class="form cols">
                <label class="field"><span>{t('Domain')}</span><input value={s.domain} onInput={(e) => (s.domain = e.currentTarget.value)} placeholder={t('panel.example.com')} required /></label>
                <label class="field"><span>{t('Email (optional)')}</span><input value={s.email} onInput={(e) => (s.email = e.currentTarget.value)} type="email" placeholder={t('For expiry notices')} /></label>
              </div>
              <Show when={st().tls.issued_at}><div class="muted small">{t('Certificate for {0} issued {1}.', [st().tls.domain, date(st().tls.issued_at)])}</div></Show>
              <Switch>
                <Match when={s.task?.status === 'running'}><div class="note row"><span class="spin" />{t('Getting the certificate...')}</div></Match>
                <Match when={s.task?.status === 'failed'}><div class="note bad">{s.task.log}</div></Match>
                <Match when={s.task?.status === 'done'}><div class="note ok">{s.task.log}</div></Match>
              </Switch>
              <div class="row">
                <button class="btn primary" disabled={s.task?.status === 'running'}>{st().tls.enabled ? t('Get a new certificate') : t('Turn on HTTPS')}</button>
                <Show when={st().tls.enabled}><button type="button" class="btn" onClick={disableTls}>{t('Turn off HTTPS')}</button></Show>
              </div>
            </form>

            <form class="card form" onSubmit={savePolicies}>
              <h2>{t('Resellers')}</h2>
              <p class="muted m0">{t('What resellers may do. Their accounts never get more than the reseller has. Branding is set on the Branding page.')}</p>
              <For each={s.policies}>{(p) => <label class="check"><input type="checkbox" checked={p.on} onChange={(e) => (p.on = e.currentTarget.checked)} />{t(p.label)}</label>}</For>
              <div><button class="btn primary">{t('Save')}</button></div>
            </form>
          </div>
        )}
      </Show>
    </>
  )
}
