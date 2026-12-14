import { createMemo, createSignal, For, Match, onCleanup, onMount, Show, Switch } from 'solid-js'
import Icon from '../components/Icon'
import BrandIcon from '../components/BrandIcon'
import { logoFor } from '../logos'
import Meter from '../components/Meter'
import Overview from '../components/layout/Overview'
import ToolGroups from '../components/layout/ToolGroups'
import { session, get, bytes, mb, limit, duration, copy } from '../api'
import { navGroups } from '../nav'
import { brand } from '../brand'
import { tasks } from '../tasks'
import { t } from '../i18n'

type Item = { tone: 'bad' | 'warn'; text: string; to: string }
const quiet = <T,>(p: Promise<T>) => p.catch(() => null as T)
const pct = (a: number, b: number) => (b ? Math.round((a / b) * 100) : 0)
const lim = (n: number) => (n > 0 ? n : 0)

function CopyBtn(props: { text: string }) {
  return (
    <button class="btn sm icon ghost copy-btn" title={t('Copy')} aria-label={t('Copy')} onClick={() => copy(props.text)}><Icon name="copy" size={14} /></button>
  )
}
function Row(props: { label: string; children: any }) {
  return <div class="rail-row"><span>{props.label}</span><span>{props.children}</span></div>
}
function Gauge(props: { label: string; value: string; used: number; total: number }) {
  return (
    <div class="rail-meter">
      <div class="spread"><span>{props.label}</span><span>{props.value}</span></div>
      <Meter used={props.used} total={props.total} />
    </div>
  )
}

// The home of each role: what matters about the account or the server on the left,
// every tool in groups on the right.
export default function Dashboard() {
  const [ov, setOv] = createSignal<any>(null)
  const [s, setS] = createSignal<any>(null)
  const [panel, setPanel] = createSignal<any>(null)
  const [att, setAtt] = createSignal<Item[] | null>(null)
  let es: EventSource | null = null
  const role = () => session.user?.role
  const pkg = () => ov()?.package || null

  onMount(async () => {
    setOv(await get('/overview'))
    if (role() === 'admin') {
      es = new EventSource('/api/stats/stream')
      es.onmessage = (e) => setS(JSON.parse(e.data))
      get('/panel/version').then(setPanel).catch(() => {})
      loadAttention()
    }
  })
  onCleanup(() => es?.close())

  // Needs attention (admin): what is wrong, from the APIs the other pages already use.
  async function loadAttention() {
    const [svc, tk, up, certs] = await Promise.all([quiet(get('/services')), quiet(get('/tasks')), quiet(get('/updates')), quiet(get('/pages/ssl/certs'))])
    const l: Item[] = []
    const failed = (Array.isArray(svc) ? svc : []).filter((x: any) => x.active === 'failed').length
    if (failed) l.push({ tone: 'bad', text: t(failed > 1 ? '{0} services failed' : '{0} service failed', [failed]), to: '/services?filter=failed' })
    const day = Date.now() / 1000 - 86400
    const bad = (Array.isArray(tk) ? tk : []).filter((x: any) => x.status === 'failed' && (x.finished_at || x.created_at) > day).length
    if (bad) l.push({ tone: 'bad', text: t(bad > 1 ? '{0} tasks failed in the last 24 hours' : '{0} task failed in the last 24 hours', [bad]), to: '/tasks' })
    const pk = up?.packages?.length || 0
    if (pk) l.push({ tone: 'warn', text: t(pk > 1 ? '{0} system updates waiting' : '{0} system update waiting', [pk]), to: '/updates' })
    const cs = (Array.isArray(certs) ? certs : []).filter((x: any) => x.status === 'Expired' || x.status === 'Expiring')
    if (cs.length) l.push({ tone: cs.some((x: any) => x.status === 'Expired') ? 'bad' : 'warn', text: t(cs.length > 1 ? '{0} certificates expiring or expired' : '{0} certificate expiring or expired', [cs.length]), to: '/domains' })
    setAtt(l)
  }
  const diskHigh = () => (s()?.disk_total ? pct(s().disk_used, s().disk_total) : 0)
  const attention = createMemo<Item[]>(() => {
    const a = att()
    if (!a) return []
    const l = [...a]
    if (diskHigh() > 85) l.push({ tone: diskHigh() > 95 ? 'bad' : 'warn', text: t('Disk is {0}% full', [diskHigh()]), to: '/files' })
    if (panel()?.newer) l.push({ tone: 'warn', text: t('litePanel {0} is available', [panel().latest]), to: '/updates' })
    return l
  })

  // The tools: every group of the menu but the home itself.
  const groups = () => navGroups().filter((g) => g.title)
  const status = createMemo((): Record<string, string> => {
    const o = ov()
    if (!o) return {}
    if (role() === 'admin') return { '/accounts': t('{0} accounts', [o.users + o.resellers + o.admins]), '/domains': t('{0} domains', [o.domains]), '/packages': t('{0} packages', [o.packages]) }
    if (role() === 'reseller') return { '/accounts': t('{0} accounts', [o.users]), '/domains': t('{0} domains', [o.domains]), '/packages': t('{0} packages', [o.packages]) }
    return { '/domains': t('{0} domains', [o.domains]) }
  })
  // The running distribution's logo (os-release ID; Rocky's ID is "rocky", RHEL's "rhel").
  const osLogo = () => {
    const id = String(ov()?.host?.os_id || '').toLowerCase()
    const name = ({ rocky: 'rockylinux', rhel: 'redhat', 'opensuse-leap': 'opensuse', 'opensuse-tumbleweed': 'opensuse', arch: 'archlinux' } as Record<string, string>)[id] || id
    return name && logoFor(name) ? name : ''
  }
  const initials = () => (session.user?.username || '?').slice(0, 2).toUpperCase()
  const unl = (n?: number) => (n ? mb(n) : t('Unlimited'))
  const ipRow = () => (
    <Row label={t('IP address')}>{ov().ip || '-'}<Show when={ov().ip}><CopyBtn text={ov().ip} /></Show></Row>
  )

  const userRail = () => {
    const o = ov()
    const ns = () => (o.nameservers?.length ? o.nameservers.join(', ') : o.hostname)
    return (
      <>
        <div class="rail-sec">
          <div class="rail-id"><span class="rail-avatar">{initials()}</span><div><b>{session.user?.username}</b><span class="muted small">{pkg() ? t('Package {0}', [pkg().name]) : t('No package')}</span></div></div>
          <Show when={o.main_domain}><a href={`/domains/${o.main_domain}`} class="rail-row c-inherit"><span>{t('Main domain')}</span><span>{o.main_domain}</span></a></Show>
        </div>
        <div class="rail-sec">
          <h3>{t('Usage')}</h3>
          <Show when={o.usage}>
            <Gauge label={t('Disk')} value={`${o.usage.disk_mb ? mb(o.usage.disk_mb) : '0 MB'} / ${unl(pkg()?.disk_mb)}`} used={o.usage.disk_mb} total={lim(pkg()?.disk_mb || 0)} />
          </Show>
          <Show when={o.usage && o.usage.bandwidth_mb != null}>
            <Gauge label={t('Bandwidth this month')} value={`${mb(o.usage.bandwidth_mb)} / ${unl(pkg()?.bandwidth_mb)}`} used={o.usage.bandwidth_mb} total={lim(pkg()?.bandwidth_mb || 0)} />
          </Show>
          <Show when={o.usage && pkg()?.inodes}>
            <Gauge label={t('Files')} value={`${o.usage.inodes.toLocaleString()} / ${pkg().inodes.toLocaleString()}`} used={o.usage.inodes} total={pkg().inodes} />
          </Show>
          <Gauge label={t('Domains')} value={`${o.domains} / ${limit(pkg()?.domains || 0)}`} used={o.domains} total={lim(pkg()?.domains || 0)} />
          <Gauge label={t('Subdomains')} value={`${o.subdomains} / ${limit(pkg()?.subdomains || 0)}`} used={o.subdomains} total={lim(pkg()?.subdomains || 0)} />
          <Row label={t('Domain aliases')}>{o.aliases} / {limit(pkg()?.aliases || 0)}</Row>
        </div>
        <div class="rail-sec">
          <h3>{t('Server')}</h3>
          {ipRow()}
          <Row label={t('Server name')}>{o.hostname}</Row>
          <Row label={t('Name servers')}>{ns()}<CopyBtn text={o.nameservers?.length ? o.nameservers.join('\n') : o.hostname} /></Row>
        </div>
      </>
    )
  }

  const resellerRail = () => {
    const o = ov()
    return (
      <>
        <div class="rail-sec">
          <div class="rail-id"><span class="rail-avatar">{initials()}</span><div><b>{brand.name || session.user?.username}</b><span class="muted small">{pkg() ? t('Reseller package {0}', [pkg().name]) : t('Reseller')}</span></div></div>
        </div>
        <div class="rail-sec">
          <h3>{t('Your allocation')}</h3>
          <Gauge label={t('Accounts')} value={`${o.users} / ${limit(pkg()?.max_users || 0)}`} used={o.users} total={lim(pkg()?.max_users || 0)} />
          <Gauge label={t('Disk given out')} value={`${o.allocated.disk_mb ? mb(o.allocated.disk_mb) : '0 MB'} / ${unl(pkg()?.disk_mb)}`} used={o.allocated.disk_mb} total={lim(pkg()?.disk_mb || 0)} />
          <Gauge label={t('Bandwidth given out')} value={`${o.allocated.bandwidth_mb ? mb(o.allocated.bandwidth_mb) : '0 MB'} / ${unl(pkg()?.bandwidth_mb)}`} used={o.allocated.bandwidth_mb} total={lim(pkg()?.bandwidth_mb || 0)} />
          <Row label={t('Domains')}>{o.domains}</Row>
          <Row label={t('Suspended')}>{o.suspended}</Row>
        </div>
        <div class="rail-sec">
          <h3>{t('Server')}</h3>
          {ipRow()}
          <Row label={t('Server name')}>{o.hostname}</Row>
        </div>
      </>
    )
  }

  const adminRail = () => {
    const o = ov()
    return (
      <>
        <div class="rail-sec">
          <div class="rail-id">
            <Show when={osLogo()} fallback={<span class="rail-avatar"><Icon name="server" size={20} /></span>}>
              <span class="rail-avatar os" title={o.host?.os}><BrandIcon name={osLogo()} size={40} /></span>
            </Show>
            <div><b>{o.host?.hostname}</b><span class="muted small">{o.host?.os}</span></div>
          </div>
          {ipRow()}
          <Row label={t('Kernel')}>{o.host?.kernel}</Row>
          <Row label={t('Uptime')}>{s() ? duration(s().uptime) : '-'}</Row>
          <Row label="CPU">{o.host?.cpus} × {(o.host?.cpu_model || '').replace(/\(.*?\)/g, '').trim()}</Row>
        </div>
        <div class="rail-sec">
          <h3>{t('Usage')}</h3>
          <Gauge label="CPU" value={s() ? s().cpu.toFixed(1) + '%' : '-'} used={s()?.cpu || 0} total={100} />
          <Gauge label={t('Memory')} value={s() ? `${bytes(s().mem_used)} / ${bytes(s().mem_total)}` : '-'} used={s()?.mem_used || 0} total={s()?.mem_total || 0} />
          <Gauge label={t('Disk')} value={s() ? `${bytes(s().disk_used)} / ${bytes(s().disk_total)}` : '-'} used={s()?.disk_used || 0} total={s()?.disk_total || 0} />
          <Row label={t('Load')}>{s() ? s().load.map((x: number) => x.toFixed(2)).join(' ') : '-'}</Row>
          <Row label={t('Network')}>{s() ? `↓ ${bytes(s().rx_rate)}/s · ↑ ${bytes(s().tx_rate)}/s` : '-'}</Row>
        </div>
        <div class="rail-sec">
          <h3>litePanel</h3>
          <Row label={t('Version')}>{session.version}</Row>
          <Show when={panel()?.newer}><a href="/updates" class="rail-row c-inherit"><span>{t('Update')}</span><span class="badge brand">{panel().latest}</span></a></Show>
          <a href="/tasks" class="rail-row c-inherit"><span>{t('Running tasks')}</span><span>{tasks.running.length}</span></a>
        </div>
      </>
    )
  }

  const strip = (items: [string, number, string][]) => (
    <div class="ov-strip">
      <For each={items}>{([to, n, label]) => <a href={to} class="c-inherit"><b>{n}</b><span>{label}</span></a>}</For>
    </div>
  )

  return (
    <>
      <div class="page-head">
        <div>
          <h1>{t('Welcome back, {0}', [session.user?.username])}</h1>
          <p>{role() === 'admin' ? t('Your server at a glance, and every tool.') : role() === 'reseller' ? t('Your accounts at a glance, and every tool.') : t('Your account at a glance, and every tool.')}</p>
        </div>
      </div>

      <Show when={ov()} fallback={<div class="empty"><span class="spin" /></div>}>
        <Overview rail={<Switch fallback={adminRail()}><Match when={role() === 'user'}>{userRail()}</Match><Match when={role() === 'reseller'}>{resellerRail()}</Match></Switch>}>
          <Show when={attention().length}>
            <div class="card attention">
              <h2>{t('Needs attention')}</h2>
              <For each={attention()}>
                {(a) => <a href={a.to} class="rail-row c-inherit"><span class="row gap-2 nowrap"><span class={`dot ${a.tone}`} />{a.text}</span><Icon name="chevron" size={14} /></a>}
              </For>
            </div>
          </Show>
          <Switch>
            <Match when={role() === 'admin'}>
              {strip([
                ['/accounts?tab=user', ov().users, t('Hosting accounts')],
                ['/accounts?tab=reseller', ov().resellers, t('Resellers')],
                ['/domains', ov().domains, t('Domains')],
                ['/packages', ov().packages, t('Packages')],
                ['/accounts?tab=suspended', ov().suspended, t('Suspended')],
              ])}
            </Match>
            <Match when={role() === 'reseller'}>
              {strip([
                ['/accounts', ov().users, t('Accounts')],
                ['/domains', ov().domains, t('Domains')],
                ['/packages', ov().packages, t('Packages')],
                ['/accounts?tab=suspended', ov().suspended, t('Suspended')],
              ])}
            </Match>
          </Switch>
          <ToolGroups groups={groups()} status={status()} />
        </Overview>
      </Show>
    </>
  )
}
