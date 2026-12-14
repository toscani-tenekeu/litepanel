import { createEffect, For, Match, on, onMount, Show, Switch } from 'solid-js'
import { createMutable } from 'solid-js/store'
import { useParams } from '@solidjs/router'
import Icon from '../components/Icon'
import FeatureIcon from '../components/FeatureIcon'
import { lookFor } from '../look'
import { t } from '../i18n'
import { session, get, post, attempt, copy, toast, date, confirmAction, loadSession } from '../api'

const quiet = <T,>(p: Promise<T>) => p.catch(() => null as T)

// One page per domain: another name starts the page afresh.
export default function DomainDetail() {
  const params = useParams()
  return <Show when={params.name} keyed>{(n) => <Detail name={n} />}</Show>
}

// One domain and everything about it, like DirectAdmin's domain view: its status at a
// glance, every tool that applies to it, then its certificate, apps, email and DNS.
function Detail(props: { name: string }) {
  const name = props.name
  const s = createMutable({
    dom: null as any,
    others: [] as string[],
    ssl: null as any,
    dns: [] as any[],
    mail: [] as any[],
    app: null as any,
    git: null as any,
    run: null as any,
    php: null as any,
    visits: null as any,
    busy: false,
    loading: true,
    // Connection check: where the name points, its name servers, why HTTPS waits.
    conn: null as any,
    checking: false,
  })
  const has = (addon: string, id: string) => session.pages.some((p: any) => p.addon === addon && p.id === id)
  const canLoginAs = () => session.user?.role !== 'reseller' || session.policies?.reseller_login_as !== false
  const isUser = () => session.user?.role === 'user'
  // Expiring still serves HTTPS and renews by itself: it counts as secure.
  const secure = () => s.ssl?.status === 'Active' || s.ssl?.status === 'Expiring'
  const scheme = () => (secure() ? 'https' : 'http')
  const filesTo = `/files?path=${encodeURIComponent(`sites/${name}/public`)}`
  const canFiles = () => !!session.user?.system_user && !session.features_off?.includes('files')

  async function load() {
    s.loading = true
    const all = await get('/domains')
    const list = Array.isArray(all) ? all : []
    s.dom = list.find((d: any) => d.name === name) || null
    // Subdomains with a page of their own are shown there, not here.
    s.others = list.filter((d: any) => d.name !== name).map((d: any) => d.name)
    if (!isUser()) return (s.loading = false)
    const [c, r, m, a, g, n, p, v] = await Promise.all([
      has('ssl', 'certs') ? quiet(get('/pages/ssl/certs')) : null,
      has('dns', 'dns') ? quiet(get('/pages/dns/dns')) : null,
      has('mail', 'mailboxes') ? quiet(get('/pages/mail/mailboxes')) : null,
      has('apps', 'apps') ? quiet(get('/pages/apps/apps')) : null,
      has('git', 'repos') ? quiet(get('/pages/git/repos')) : null,
      // Node.js and Python apps (one page each; older versions had one page for both).
      Promise.all(['node', 'python', 'apps'].map((k) => (has('runtimes', k) ? quiet(get(`/pages/runtimes/${k}`)) : null))).then((l) => l.flatMap((x: any) => x || [])),
      has('php', 'versions') ? quiet(get('/pages/php/versions')) : null,
      has('stats', 'visitors') ? quiet(get('/pages/stats/visitors')) : null,
    ])
    s.ssl = (c || []).find((x: any) => x.domain === name) || null
    const own = (h0: string) => {
      const host = h0.replace(/\.$/, '')
      if (host === name) return true
      if (!host.endsWith(`.${name}`)) return false
      return !s.others.some((o) => host === o || host.endsWith(`.${o}`))
    }
    s.dns = (r || []).filter((x: any) => own(x.name))
    s.mail = (m || []).filter((x: any) => String(x.address || '').endsWith(`@${name}`))
    s.app = (a || []).find((x: any) => x.id === name) || null
    s.git = (g || []).find((x: any) => x.id === name) || null
    s.run = (n || []).find((x: any) => x.domain === name) || null
    s.php = (p || []).find((x: any) => x.domain === name) || null
    s.visits = (v || []).find((x: any) => x.domain === name) || null
    s.loading = false
  }
  onMount(load)

  async function check() {
    if (!s.dom) return
    s.checking = true
    try {
      s.conn = await get(`/domains/${s.dom.id}/check`)
    } catch (e: any) {
      toast(e.message, 'error')
    }
    s.checking = false
  }
  createEffect(on(() => s.dom?.id, (id) => {
    s.conn = null
    if (id && isUser()) check()
  }))
  const here = () => s.conn?.a_here === true
  const httpsLine = () => {
    if (secure()) return { tone: 'ok', text: t('HTTPS: issued') }
    const err = s.ssl?.error || s.ssl?.last_error
    if (err) return { tone: 'bad', text: t('HTTPS: failed: {0}', [err]) }
    if (s.conn && !here()) return { tone: 'warn', text: t('HTTPS: waiting for DNS') }
    return { tone: 'warn', text: t('HTTPS: not issued yet, use Get a certificate') }
  }
  // A DNS name as the zone shows it: @ for the domain itself, www for www.<domain>.
  const relName = (n: string) => (n === name ? '@' : n.endsWith('.' + name) ? n.slice(0, -name.length - 1) : n)

  async function loginAs() {
    const o = s.dom.owner
    if (!(await confirmAction('Log in as', t("Open {0}'s panel? You act as this account (it is recorded in Activity) until you go back.", [o]), 'Log in as'))) return
    if (await attempt(() => post(`/accounts/${s.dom.user_id}/login-as`))) {
      await loadSession()
      // Same address, now as the account: load it again.
      load()
    }
  }

  async function getCert() {
    if (!(await confirmAction(secure() ? 'Renew certificate' : 'Get a certificate', t("Ask Let's Encrypt for a certificate for {0}? It must point to this server. Let's Encrypt limits how often a name can be renewed, so do it only when needed: it also renews by itself.", [name]), secure() ? 'Renew' : 'Get it'))) return
    s.busy = true
    try {
      const r = await post(`/pages/ssl/certs/${encodeURIComponent(name)}/issue`, { inputs: {} })
      toast(r.message || 'Certificate ready')
    } catch (e: any) {
      toast(e.message, 'error')
    }
    s.busy = false
    load()
  }
  async function pull() {
    if (!(await confirmAction('Pull now', t("Update {0} from its Git repository? Files you changed by hand in that folder are replaced by the repository's.", [name]), 'Pull'))) return
    if (await attempt(() => post(`/pages/git/repos/${encodeURIComponent(name)}/pull`, { inputs: {} }), 'Updated')) load()
  }

  // The website: what runs on it, in one line.
  const runs = () => (s.app ? `${s.app.app} ${s.app.version || ''}`.trim() : s.run ? s.run.runtime : s.git ? 'Git deploy' : 'Your own files')
  const sslTone = () => (s.ssl?.status === 'Active' ? 'ok' : s.ssl?.status === 'Expired' ? 'bad' : 'warn')
  // Addon pages keep this domain as their context.
  const toolTo = (to: string) => (to.startsWith('/p/') ? `${to}?domain=${encodeURIComponent(name)}` : to)

  // Every tool that applies to a domain, when the account has it.
  const tools = () =>
    [
      canFiles() && { to: filesTo, key: '/files', label: 'Website files' },
      has('php', 'versions') && { to: '/p/php/versions', key: 'php/versions', label: 'PHP version' },
      has('ssl', 'certs') && { to: '/p/ssl/certs', key: 'ssl/certs', label: 'SSL certificate' },
      has('nginx', 'redirects') && { to: '/p/nginx/redirects', key: 'nginx/redirects', label: 'Redirects' },
      has('nginx', 'protected') && { to: '/p/nginx/protected', key: 'nginx/protected', label: 'Protected folders' },
      has('nginx', 'errorpages') && { to: '/p/nginx/errorpages', key: 'nginx/errorpages', label: 'Error pages' },
      has('mail', 'mailboxes') && { to: '/p/mail/mailboxes', key: 'mail/mailboxes', label: 'Email accounts' },
      has('mail', 'forwarders') && { to: '/p/mail/forwarders', key: 'mail/forwarders', label: 'Forwarders' },
      has('dns', 'dns') && { to: '/p/dns/dns', key: 'dns/dns', label: 'DNS records' },
      has('apps', 'apps') && { to: '/p/apps/apps', key: 'apps/apps', label: 'Apps' },
      has('git', 'repos') && { to: '/p/git/repos', key: 'git/repos', label: 'Git deploy' },
      has('runtimes', 'node') && { to: '/p/runtimes/node', key: 'runtimes/node', label: 'Node.js' },
      has('runtimes', 'python') && { to: '/p/runtimes/python', key: 'runtimes/python', label: 'Python' },
      has('runtimes', 'apps') && { to: '/p/runtimes/apps', key: 'runtimes/apps', label: 'Node.js & Python' },
      has('stats', 'visitors') && { to: '/p/stats/visitors', key: 'stats/visitors', label: 'Visitors' },
      has('backups', 'backups') && { to: '/p/backups/backups', key: 'backups/backups', label: 'Backups' },
    ].filter(Boolean) as { to: string; key: string; label: string }[]

  const Dot = (p: { tone?: string; class?: string }) => <span class={`dot ${p.tone || ''}`} />
  const CopyIcon = (p: { text: string }) => <button class="btn sm icon ghost" title={t('Copy')} aria-label={t('Copy')} onClick={() => copy(p.text)}><Icon name="copy" size={14} /></button>

  return (
    <div class="dh">
      <div class="dh-top">
        <div class="dh-id">
          <div class="dh-mark"><Icon name="globe" size={28} /></div>
          <div class="dh-text">
            <div class="dh-title">
              <h1 title={name}>{name}</h1>
              <a class="btn ghost icon sm" href={`${scheme()}://${name}/`} target="_blank" rel="noopener" title={t('Open the site')} aria-label={t('Open the site')}><Icon name="external" size={16} /></a>
              <button class="btn ghost icon sm" title={t('Copy')} aria-label={t('Copy')} onClick={() => copy(name)}><Icon name="copy" size={16} /></button>
            </div>
            <Show when={s.dom}>
              {(d) => (
                <div class="dh-meta small muted">
                  <span class="dh-kind"><Dot tone={d().kind === 'domain' ? 'ok' : ''} />{t(d().kind)}</span>
                  <Show when={d().parent}><span>{t('of {0}', [d().parent])}</span></Show>
                  <span>{t('added {0}', [date(d().created_at)])}</span>
                </div>
              )}
            </Show>
          </div>
        </div>
        <div class="row">
          <Show when={isUser() && canFiles()}><a class="btn primary" href={filesTo}><Icon name="folder" />{t('Website files')}</a></Show>
        </div>
      </div>

      <Switch>
        <Match when={!s.dom && !s.loading}><div class="note warn">{t('This domain was not found.')}</div></Match>
        <Match when={s.dom && !isUser()}>
          <div class="note">{t('This domain belongs to {0}. Use "Log in as" on the account to manage its website, email and DNS.', [s.dom.owner])}</div>
          <div class="row mt-4">
            <a class="btn" href={`/accounts/${s.dom.user_id}`}><Icon name="user" size={15} />{t('Open account {0}', [s.dom.owner])}</a>
            <Show when={canLoginAs()}><button class="btn" onClick={loginAs}><Icon name="login" size={15} />{t('Log in as {0}', [s.dom.owner])}</button></Show>
          </div>
        </Match>
        <Match when={s.dom}>
          {/* status at a glance */}
          <div class="dh-stats">
            <Show when={has('ssl', 'certs')}>
              <div class="dh-stat">
                <span class={`dh-dot ${s.loading ? '' : sslTone()}`} />
                <div><div class="muted small">HTTPS</div><b>{s.loading ? '…' : secure() ? t('Secure') : t(s.ssl?.status || 'None')}</b>
                  <Show when={s.ssl?.expires}><div class="muted small">{t('until {0}', [s.ssl.expires])}</div></Show></div>
              </div>
            </Show>
            <div class="dh-stat">
              <span class="dh-dot ok" />
              <div><div class="muted small">{t('Website')}</div><b>{s.loading ? '…' : t(runs())}</b>
                <Show when={s.php}><div class="muted small">{s.php.version}</div></Show></div>
            </div>
            <Show when={has('mail', 'mailboxes')}>
              <div class="dh-stat">
                <span class={`dh-dot ${s.mail.length ? 'ok' : ''}`} />
                <div><div class="muted small">{t('Email')}</div><b>{t('{0} account(s)', [s.mail.length])}</b></div>
              </div>
            </Show>
            <Show when={s.visits}>
              <div class="dh-stat">
                <span class="dh-dot ok" />
                <div><div class="muted small">{t('Visitors (30 days)')}</div><b>{s.visits.month}</b>
                  <div class="muted small">{t('{0} today', [s.visits.today])}</div></div>
              </div>
            </Show>
          </div>

          {/* tools */}
          <div class="dh-tools">
            <For each={tools()}>
              {(x) => (
                <a href={toolTo(x.to)} class="dh-tool">
                  <FeatureIcon look={lookFor(x.key)} size={30} />
                  <span>{t(x.label)}</span>
                </a>
              )}
            </For>
          </div>

          {/* details */}
          <div class="grid g2 dh-cards">
            <Show when={s.dom.kind !== 'alias'}>
              <div class="card">
                <div class="spread"><h2><Icon name="dns" /> {t('Connection')}</h2>
                  <button class="btn sm" disabled={s.checking} onClick={check}><Show when={s.checking} fallback={<Icon name="refresh" size={15} />}><span class="spin" /></Show>{t('Check again')}</button></div>
                <Show when={s.conn} fallback={<div class="empty"><span class="spin" /></div>}>
                  {(c) => (
                    <>
                      <Show when={!c().lookup_failed} fallback={<p class="muted">{t('The public DNS could not be reached. Try again in a moment.')}</p>}>
                        <div class="row gap-2 nowrap"><Dot tone={here() ? 'ok' : 'bad'} />{here() ? t('Points to this server') : c().a.length ? t('Points to {0} (not here)', [c().a.join(', ')]) : t('Does not point anywhere yet')}</div>
                        <Show when={c().www.length || here()}><div class="row gap-2 nowrap"><Dot tone={c().www_here ? 'ok' : 'warn'} />{c().www_here ? t('www points to this server') : t('www does not point to this server')}</div></Show>
                        <Show when={c().aaaa.length}><div class="row gap-2 nowrap muted small"><Dot />{t('IPv6 (AAAA): {0}', [c().aaaa.join(', ')])}</div></Show>
                        <div class="row gap-2 nowrap"><Dot tone={c().ns_here ? 'ok' : 'warn'} />{c().ns_here ? t('Name servers: ours ({0})', [c().ns.join(', ')]) : c().ns.length ? t('Name servers: elsewhere ({0})', [c().ns.join(', ')]) : t('Name servers: not found')}</div>
                      </Show>
                      <div class="row gap-2 nowrap"><Dot tone={httpsLine().tone} />{httpsLine().text}</div>
                      <Show when={!c().lookup_failed && !here()}>
                        <p class="muted small">{t('At your registrar, set either these name servers, or one A record.')}</p>
                        <For each={c().ns_ours}>{(n: string) => <div class="row gap-2"><code>{n}</code><CopyIcon text={n} /></div>}</For>
                        <Show when={c().server_ip}><div class="row gap-2"><span class="muted small">A</span><code>{c().server_ip}</code><CopyIcon text={c().server_ip} /></div></Show>
                      </Show>
                    </>
                  )}
                </Show>
              </div>
            </Show>

            <Show when={has('ssl', 'certs')}>
              <div class="card">
                <div class="spread"><h2><Icon name="lock" /> {t('SSL certificate')}</h2>
                  <span class="badge" classList={{ ok: s.ssl?.status === 'Active', bad: s.ssl?.status === 'Expired', warn: !!s.ssl && s.ssl.status !== 'Active' && s.ssl.status !== 'Expired' }}>{t(s.ssl?.status || 'None')}</span></div>
                <Show when={secure()} fallback={<p class="muted">{t('Visitors get a warning without one. It is free and renews by itself.')}</p>}>
                  <p class="muted">{t('Valid until {0}. It renews by itself.', [s.ssl.expires])}<br /><span class="small trunc-line" title={s.ssl.names}>{s.ssl.names}</span></p>
                </Show>
                <button class="btn sm" disabled={s.busy} onClick={getCert}><Show when={s.busy} fallback={<Icon name="refresh" size={15} />}><span class="spin" /></Show>{t(secure() ? 'Renew now' : 'Get a certificate')}</button>
              </div>
            </Show>

            <div class="card">
              <div class="spread"><h2><Icon name="apps" /> {t('On this domain')}</h2></div>
              <Switch fallback={<>
                <p class="muted">{t('Your website files, served from sites/{0}/public.', [name])}</p>
                <div class="row">
                  <Show when={has('apps', 'apps')}><a class="btn sm" href={toolTo('/p/apps/apps')}>{t('Install an app')}</a></Show>
                  <Show when={has('git', 'repos')}><a class="btn sm" href={toolTo('/p/git/repos')}>{t('Deploy from Git')}</a></Show>
                </div>
              </>}>
                <Match when={s.app}>
                  <p><b>{s.app.app} {s.app.version}</b> <span class="muted">· {t('database {0}', [s.app.database || '-'])}</span></p>
                  <a class="btn sm" href={toolTo('/p/apps/apps')}>{t('Manage the app')}</a>
                </Match>
                <Match when={s.run}>
                  <p><b>{s.run.runtime}</b> · {s.run.folder} · <span class={`badge ${s.run.status === 'Running' ? 'ok' : 'warn'}`}>{t(s.run.status)}</span></p>
                  <a class="btn sm" href={toolTo(has('runtimes', 'apps') ? '/p/runtimes/apps' : String(s.run.runtime).startsWith('Python') ? '/p/runtimes/python' : '/p/runtimes/node')}>{t('Manage the app')}</a>
                </Match>
                <Match when={s.git}>
                  <p class="trunc-line" title={s.git.url}><b>Git</b> · {s.git.url} ({s.git.branch})</p><p class="muted small trunc-line">{s.git.commit}</p>
                  <button class="btn sm" onClick={pull}>{t('Pull now')}</button>
                </Match>
              </Switch>
            </div>

            <Show when={has('mail', 'mailboxes')}>
              <div class="card">
                <div class="spread"><h2><Icon name="mail" /> {t('Email')}</h2><a class="btn sm" href={toolTo('/p/mail/mailboxes')}><Icon name="plus" size={15} />{t('New email account')}</a></div>
                <Show when={s.mail.length} fallback={<p class="muted">{t('No email account on this domain yet.')}</p>}>
                  <table><tbody>
                    <For each={s.mail}>{(m) => <tr><td><Icon name="mail" size={15} class="muted" /> {m.address}</td><td class="muted small ta-r">{m.used} / {m.quota}</td></tr>}</For>
                  </tbody></table>
                </Show>
              </div>
            </Show>

            <Show when={has('dns', 'dns')}>
              <div class="card">
                <div class="spread"><h2><Icon name="dns" /> {t('DNS records')}</h2><a class="btn sm" href={toolTo('/p/dns/dns')}>{t('Edit records')}</a></div>
                <Show when={s.dns.length} fallback={<p class="muted">{t('No DNS record here for this name.')}</p>}>
                  <table><tbody>
                    <For each={s.dns.slice(0, 8)}>{(r) => <tr><td style={{ width: '4rem' }}><span class="badge">{r.type}</span></td><td class="small">{relName(r.name)}</td><td class="mono small trunc" title={r.content}>{r.content}</td><td class="ta-r"><CopyIcon text={r.content} /></td></tr>}</For>
                  </tbody></table>
                </Show>
                <Show when={s.dns.length > 8}><p class="muted small">{t('and {0} more', [s.dns.length - 8])}</p></Show>
              </div>
            </Show>
          </div>
        </Match>
      </Switch>
    </div>
  )
}
