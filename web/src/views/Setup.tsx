import { For, Match, onMount, Show, Switch } from 'solid-js'
import { createMutable } from 'solid-js/store'
import { useNavigate, useParams } from '@solidjs/router'
import { brand, brandLogo, customName } from '../brand'
import Logo from '../components/Logo'
import Icon from '../components/Icon'
import LangSwitch from '../components/LangSwitch'
import { get, post, put, loadSession, waitTask } from '../api'
import { learn, t } from '../i18n'

type Result = { id: string; name: string; state: 'wait' | 'run' | 'ok' | 'bad'; note?: string }

const names = ['Admin account', 'Hostname and HTTPS', 'Existing services', 'Addons', 'Done']
const groups: Record<string, string> = { web: 'Web server', database: 'Database', mail: 'Mail', dns: 'DNS', firewall: 'Firewall' }
const tail = (log: unknown) => String(log || '').split('\n').filter(Boolean).slice(-2).join(' ')

export default function Setup() {
  const params = useParams()
  const navigate = useNavigate()
  const token = String(params.token || '')

  // step: -2 bad link, -1 checking, 0 admin, 1 hostname and HTTPS, 2 existing services, 3 addons, 4 done
  const s = createMutable({
    step: -1,
    error: '',
    busy: false,
    username: 'admin',
    email: '',
    password: '',
    password2: '',
    hostname: '',
    detectedHost: '',
    wantTls: false,
    tlsEmail: '',
    port: 8899,
    found: [] as any[],
    installed: [] as string[],
    catalog: null as any[] | null,
    catalogError: '',
    adopt: {} as Record<string, boolean>,
    picked: {} as Record<string, boolean>,
    recommended: [] as string[],
    results: [] as Result[],
    redirectTo: '',
  })

  onMount(async () => {
    try {
      const r = await get(`/setup/check/${encodeURIComponent(token)}`)
      s.hostname = s.detectedHost = r.hostname
      s.step = 0
    } catch (e: any) {
      // The page was reloaded after the admin account was created: carry on where it stopped.
      if (await resume()) return
      s.error = e.message
      s.step = -2
    }
  })

  async function resume() {
    try {
      await loadSession()
      await loadServer()
      return true
    } catch {
      return false
    }
  }

  // What the steps after the admin account need.
  async function loadServer() {
    const d = await get('/setup/detect')
    s.found = d.services
    s.installed = d.installed
    s.recommended = d.recommended
    s.port = d.port
    s.hostname ||= d.hostname
    s.detectedHost ||= d.hostname
    s.step = 1
    // The catalog can be slow or unreachable: load it in the background.
    get('/addons/catalog')
      .then((c) => {
        s.catalog = c.addons || []
        learn(s.catalog!)
        for (const id of s.recommended) s.picked[id] = true
      })
      .catch((e) => {
        s.catalog = []
        s.catalogError = e.message
      })
  }

  const addonInfo = (id: string) => (s.catalog || []).find((c) => c.id === id)
  const adoptable = (x: any) => !!x.addon && !!addonInfo(x.addon) && !s.installed.includes(x.addon)
  const managed = (x: any) => !!x.addon && s.installed.includes(x.addon)
  const offered = () => {
    const claimed = new Set(s.found.filter((x) => x.addon).map((x) => x.addon as string))
    return (s.catalog || []).filter((c) => s.recommended.includes(c.id) && !s.installed.includes(c.id) && !claimed.has(c.id))
  }
  const working = () => s.step === 4 && s.results.some((r) => r.state === 'wait' || r.state === 'run')

  async function createAdmin(e: Event) {
    e.preventDefault()
    s.error = ''
    if (s.password !== s.password2) {
      s.error = 'The two passwords are not the same'
      return
    }
    s.busy = true
    try {
      await post(`/setup/admin/${encodeURIComponent(token)}`, { username: s.username, email: s.email, password: s.password })
      s.password = s.password2 = ''
      await loadSession()
      await loadServer()
    } catch (e: any) {
      s.error = e.message
    } finally {
      s.busy = false
    }
  }

  async function saveHost(e: Event) {
    e.preventDefault()
    s.error = ''
    s.busy = true
    try {
      const h = s.hostname.trim().toLowerCase()
      // Only touch the hostname when it was changed here.
      if (h && h !== s.detectedHost) await put('/settings', { hostname: h })
      s.detectedHost = h || s.detectedHost
      s.step = 2
    } catch (e: any) {
      s.error = e.message
    } finally {
      s.busy = false
    }
  }

  async function finish() {
    s.step = 4
    const list: Result[] = []
    for (const x of s.found) if (s.adopt[x.unit] && adoptable(x) && !list.some((r) => r.id === x.addon)) list.push({ id: x.addon, name: addonInfo(x.addon)?.name || x.addon, state: 'wait' })
    for (const a of offered()) if (s.picked[a.id] && !list.some((r) => r.id === a.id)) list.push({ id: a.id, name: a.name, state: 'wait' })
    s.results = list
    // Work on the store's entries, so the list updates as each addon finishes.
    for (const r of s.results) {
      r.state = 'run'
      try {
        const job = await post(`/addons/${r.id}/install`, { registry: addonInfo(r.id)?.registry })
        const done = await waitTask(job.task)
        r.state = done.status === 'done' ? 'ok' : 'bad'
        if (r.state === 'bad') r.note = tail(done.log)
      } catch (e: any) {
        r.state = 'bad'
        r.note = e.message
      }
    }
    if (s.wantTls && s.hostname) {
      s.results.push({ id: 'https', name: 'HTTPS certificate', state: 'run', note: '' })
      const r = s.results[s.results.length - 1]
      const host = s.hostname.trim().toLowerCase()
      try {
        const job = await post('/settings/tls', { domain: host, email: s.tlsEmail })
        try {
          const done = await waitTask(job.task)
          r.state = done.status === 'done' ? 'ok' : 'bad'
          if (r.state === 'bad') r.note = tail(done.log)
        } catch {
          // The panel restarts on HTTPS as soon as the certificate is in place.
          r.state = 'ok'
        }
        if (r.state === 'ok') s.redirectTo = `https://${host}:${s.port}/`
      } catch (e: any) {
        r.state = 'bad'
        r.note = e.message
      }
    }
  }

  function open() {
    if (s.redirectTo) location.href = s.redirectTo
    else navigate('/')
  }

  const Brand = (p: { lg?: boolean }) => (
    <div class="brand">
      <Show when={brandLogo()} fallback={<Show when={customName()} fallback={p.lg ? <Logo variant="full" tone="white" size={40} /> : <Logo variant="full" size={32} />}>{p.lg ? <span class="mark"><Logo size={32} /></span> : <Logo />}{brand.name}</Show>}>
        <img src={brandLogo()} alt={brand.name || 'litePanel'} class={p.lg ? 'brand-logo lg' : 'brand-logo'} />
      </Show>
    </div>
  )
  const Next = (p: { label: string; busy?: boolean; onClick?: () => void; type?: 'button' | 'submit' }) => (
    <button class="btn primary" type={p.type || 'submit'} disabled={p.busy} onClick={() => p.onClick?.()}>{t(p.label)}<Show when={p.busy} fallback={<Icon name="chevron" />}><span class="spin" /></Show></button>
  )
  const Error = () => <Show when={s.error}><div class="note bad">{t(s.error)}</div></Show>
  const Head = (p: { title: string; text: string }) => (
    <div>
      <h2>{t(p.title)}</h2>
      <p class="muted" style={{ margin: 0 }}>{t(p.text)}</p>
    </div>
  )

  return (
    <div class="login">
      <section class="login-brand" aria-hidden="true">
        <Brand lg />
        <div>
          <h1>{t('Set up your server.')}</h1>
          <p>{t('Create the admin account, pick what litePanel should look after, and you are done. Nothing that already runs is changed unless you say so.')}</p>
        </div>
        <div class="small" style={{ color: 'var(--side-muted)' }}>litePanel</div>
      </section>
      <div class="login-side">
        <div class="login-card setup-card">
          <Brand />

          <Switch>
            <Match when={s.step === -1}>
              <div class="muted row"><span class="spin" />{t('Checking the setup link...')}</div>
            </Match>
            <Match when={s.step === -2}>
              <div class="form">
                <h2>{t('Setup link')}</h2>
                <div class="note bad">{t(s.error)}</div>
                <a class="btn" href="/login">{t('Sign in')}<Icon name="chevron" /></a>
              </div>
            </Match>
            <Match when={s.step >= 0}>
              <ol class="setup-steps" aria-label={t('Steps')}>
                <For each={names}>{(n, i) => <li classList={{ on: i() === s.step, done: i() < s.step }}><span class="dot" classList={{ ok: i() < s.step }} />{t(n)}</li>}</For>
              </ol>

              <Switch>
                <Match when={s.step === 0}>
                  <form class="form" onSubmit={createAdmin}>
                    <Head title="Admin account" text="You will sign in with this account." />
                    <label class="field"><span>{t('Username')}</span><input value={s.username} onInput={(e) => (s.username = e.currentTarget.value)} autocomplete="username" required /></label>
                    <label class="field"><span>{t('Email')}</span><input value={s.email} onInput={(e) => (s.email = e.currentTarget.value)} type="email" autocomplete="email" required /></label>
                    <label class="field"><span>{t('Password')}</span><input value={s.password} onInput={(e) => (s.password = e.currentTarget.value)} type="password" autocomplete="new-password" minlength="10" required /><small>{t('At least 10 characters.')}</small></label>
                    <label class="field"><span>{t('Repeat the password')}</span><input value={s.password2} onInput={(e) => (s.password2 = e.currentTarget.value)} type="password" autocomplete="new-password" required /></label>
                    <Error />
                    <Next label="Create the account" busy={s.busy} />
                  </form>
                </Match>

                <Match when={s.step === 1}>
                  <form class="form" onSubmit={saveHost}>
                    <Head title="Hostname and HTTPS" text="The name of this server. Leave it as it is if it is already right." />
                    <label class="field"><span>{t('Hostname')}</span><input value={s.hostname} onInput={(e) => (s.hostname = e.currentTarget.value)} autocomplete="off" required /><small>{t('Detected: {0}', [s.detectedHost])}</small></label>
                    <label class="check"><input type="checkbox" checked={s.wantTls} onChange={(e) => (s.wantTls = e.currentTarget.checked)} />{t("Get an HTTPS certificate for the panel (Let's Encrypt)")}</label>
                    <Show when={s.wantTls}>
                      <label class="field"><span>{t('Email for expiry notices (optional)')}</span><input value={s.tlsEmail} onInput={(e) => (s.tlsEmail = e.currentTarget.value)} type="email" /></label>
                      <div class="note warn">{t('{0} must already point to this server and port 80 must be open. The certificate is requested at the end, then the panel restarts on HTTPS.', [s.hostname])}</div>
                    </Show>
                    <Error />
                    <div class="setup-actions"><Next label="Continue" busy={s.busy} /></div>
                  </form>
                </Match>

                <Match when={s.step === 2}>
                  <div class="form">
                    <Head title="Existing services" text="This is what already runs on this server. Adopting installs the matching addon so litePanel can manage it. Skip anything you want left alone." />
                    <Show when={s.found.length} fallback={<div class="note">{t('No web server, database, mail, DNS or firewall service was found. A clean server.')}</div>}>
                      <ul class="setup-list">
                        <For each={s.found}>
                          {(x) => (
                            <li>
                              <span class="dot" classList={{ ok: x.active }} title={x.active ? t('Running') : t('Not running')} />
                              <div class="grow">
                                <div class="strong">{x.name}</div>
                                <div class="muted small">{t(groups[x.kind])} · {x.unit} · {x.active ? t('Running') : t('Not running')}</div>
                              </div>
                              <Switch fallback={<span class="muted small">{s.catalog === null && x.addon ? t('Loading...') : t('No addon yet')}</span>}>
                                <Match when={managed(x)}><span class="badge ok">{t('Managed')}</span></Match>
                                <Match when={adoptable(x)}>
                                  <span class="seg">
                                    <button type="button" classList={{ on: !s.adopt[x.unit] }} onClick={() => (s.adopt[x.unit] = false)}>{t('Skip')}</button>
                                    <button type="button" classList={{ on: !!s.adopt[x.unit] }} onClick={() => (s.adopt[x.unit] = true)}>{t('Adopt')}</button>
                                  </span>
                                </Match>
                              </Switch>
                            </li>
                          )}
                        </For>
                      </ul>
                    </Show>
                    <Show when={s.catalogError}><div class="note warn">{t('The addon catalog could not be loaded ({0}). You can add addons later from the Addons page.', [s.catalogError])}</div></Show>
                    <div class="setup-actions"><Next label="Continue" type="button" onClick={() => (s.step = 3)} /></div>
                  </div>
                </Match>

                <Match when={s.step === 3}>
                  <div class="form">
                    <Head title="Addons" text="A few recommended addons. You can add more later from the Addons page." />
                    <Switch fallback={
                      <ul class="setup-list">
                        <For each={offered()}>
                          {(a) => (
                            <li>
                              <input id={'a-' + a.id} type="checkbox" checked={!!s.picked[a.id]} onChange={(e) => (s.picked[a.id] = e.currentTarget.checked)} />
                              <label for={'a-' + a.id} class="grow">
                                <div class="strong">{a.name}</div>
                                <div class="muted small">{a.description}</div>
                              </label>
                            </li>
                          )}
                        </For>
                      </ul>
                    }>
                      <Match when={s.catalog === null}><div class="muted row"><span class="spin" />{t('Loading the catalog...')}</div></Match>
                      <Match when={!offered().length}><div class="note">{t('Nothing more to suggest.')}</div></Match>
                    </Switch>
                    <div class="setup-actions"><Next label="Finish setup" type="button" onClick={finish} /></div>
                  </div>
                </Match>

                <Match when={s.step === 4}>
                  <div class="form">
                    <div>
                      <h2>{working() ? t('Setting up...') : t('All set')}</h2>
                      <p class="muted" style={{ margin: 0 }}>{working() ? t('This can take a few minutes. Keep this page open.') : t('litePanel is ready. You are signed in.')}</p>
                    </div>
                    <Show when={s.results.length} fallback={<div class="note ok">{t('No addons were selected.')}</div>}>
                      <ul class="setup-list">
                        <For each={s.results}>
                          {(r) => (
                            <li>
                              <Show when={r.state === 'run'} fallback={<span class="dot" classList={{ ok: r.state === 'ok', bad: r.state === 'bad' }} />}><span class="spin" /></Show>
                              <div class="grow">
                                <div class="strong">{t(r.name)}</div>
                                <Show when={r.note}><div class="muted small">{r.note}</div></Show>
                              </div>
                              <span class="muted small">{r.state === 'ok' ? t('Done') : r.state === 'bad' ? t('Failed') : r.state === 'run' ? t('Working') : t('Waiting')}</span>
                            </li>
                          )}
                        </For>
                      </ul>
                    </Show>
                    <div class="setup-actions"><Next label="Open the panel" type="button" busy={working()} onClick={open} /></div>
                  </div>
                </Match>
              </Switch>
            </Match>
          </Switch>

          <LangSwitch />
        </div>
      </div>
    </div>
  )
}
