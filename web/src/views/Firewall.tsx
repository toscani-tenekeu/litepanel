import { For, Match, onCleanup, onMount, Show, Switch } from 'solid-js'
import { createMutable } from 'solid-js/store'
import Icon from '../components/Icon'
import Modal from '../components/Modal'
import { get, put, post, attempt, toast } from '../api'
import { t } from '../i18n'

type Proto = 'tcp' | 'udp'
type Range = { from: number; to: number }

// Well-known ports, to name what listens and to suggest.
const NAMES: Record<string, string> = {
  'tcp/21': 'FTP', 'tcp/22': 'SSH', 'tcp/25': 'SMTP (mail between servers)', 'tcp/53': 'DNS', 'udp/53': 'DNS',
  'tcp/80': 'Websites (HTTP)', 'tcp/110': 'POP3', 'tcp/143': 'IMAP', 'tcp/443': 'Websites (HTTPS)', 'udp/443': 'HTTP/3',
  'tcp/465': 'SMTP over TLS (sending mail)', 'tcp/587': 'Submission (sending mail)', 'tcp/993': 'IMAP over TLS', 'tcp/995': 'POP3 over TLS',
  'tcp/3306': 'MariaDB / MySQL', 'tcp/5432': 'PostgreSQL', 'tcp/6379': 'Redis', 'tcp/27017': 'MongoDB', 'tcp/8443': 'HTTPS (alternate)',
}
// Databases and the like should not be reachable from the internet.
const PRIVATE = new Set(['tcp/3306', 'tcp/5432', 'tcp/6379', 'tcp/27017', 'tcp/11211'])
const nameOf = (proto: string, port: number) => NAMES[`${proto}/${port}`] || ''

// Consecutive ports shown as one range.
function groups(list: number[]) {
  const out: Range[] = []
  for (const p of [...list].sort((x, y) => x - y)) {
    const last = out[out.length - 1]
    if (last && p === last.to + 1) last.to = p
    else out.push({ from: p, to: p })
  }
  return out
}
const rangeLabel = (g: Range) => (g.from === g.to ? String(g.from) : `${g.from}-${g.to}`)
const without = (list: number[], g: Range) => list.filter((x) => x < g.from || x > g.to)

export default function Firewall() {
  const s = createMutable({
    st: null as any,
    saved: { enabled: false, tcp: [] as number[], udp: [] as number[] },
    enabled: false,
    tcp: [] as number[],
    udp: [] as number[],
    blocked: [] as { value: string; note: string }[],
    newTcp: '',
    newUdp: '',
    newIp: '',
    newNote: '',
    busy: false,
    review: null as { risks: string[]; notes: string[] } | null,
    trial: 0, // seconds left before new rules undo themselves
  })
  let timer: number | undefined

  async function load() {
    const r = await get('/firewall')
    s.st = r.status
    s.enabled = r.enabled
    s.tcp = r.tcp
    s.udp = r.udp
    s.blocked = r.blocked
    s.saved = { enabled: r.enabled, tcp: [...r.tcp], udp: [...r.udp] }
  }
  onMount(load)
  onCleanup(() => clearInterval(timer))

  const always = (): number[] => s.st?.always_open || []
  const isOpen = (proto: string, port: number) => (proto === 'tcp' ? always().includes(port) || s.tcp.includes(port) : s.udp.includes(port))
  const services = () =>
    (s.st?.listening || []).map((l: any) => ({
      ...l,
      name: nameOf(l.proto, l.port),
      always: l.proto === 'tcp' && always().includes(l.port),
      open: isOpen(l.proto, l.port),
      private: PRIVATE.has(`${l.proto}/${l.port}`),
    }))
  // Running services the firewall would cut off (databases are left out on purpose).
  const suggested = () => services().filter((x: any) => !x.open && !x.private)

  // A port, or a range like 30000-30099 (FTP passive ports, for example).
  function addPort(proto: Proto, v: string | number) {
    const m = String(v).trim().match(/^(\d{1,5})(?:\s*[-:]\s*(\d{1,5}))?$/)
    const a = m ? Number(m[1]) : 0
    const b = m && m[2] ? Number(m[2]) : a
    if (!(a > 0 && b < 65536 && a <= b)) return toast('Use a port from 1 to 65535, or a range like 30000-30099', 'error')
    if (b - a >= 1000) return toast('A range can hold up to 1000 ports', 'error')
    const add: number[] = []
    for (let p = a; p <= b; p++) if (!s[proto].includes(p)) add.push(p)
    s[proto] = [...s[proto], ...add].sort((x, y) => x - y)
  }
  const open = (proto: Proto, port: number) => addPort(proto, port)
  function openSuggested() {
    for (const x of suggested()) open(x.proto, x.port)
  }
  function addIp(e: Event) {
    e.preventDefault()
    const v = s.newIp.trim()
    if (!v) return
    if (s.blocked.some((b) => b.value === v)) return toast('Already blocked', 'error')
    s.blocked.push({ value: v, note: s.newNote.trim() })
    s.newIp = s.newNote = ''
  }

  // What could go wrong with these rules, from what runs on the server now. The admin decides.
  function risks() {
    const r: string[] = []
    const n: string[] = []
    if (s.enabled) {
      for (const x of services()) {
        if (!x.open && !x.private) r.push(t('{0} ({1} {2}, {3}) is running but its port is closed: it becomes unreachable.', [x.name || x.process, x.proto.toUpperCase(), x.port, x.process]))
      }
      for (const x of services()) {
        if (x.open && x.private && !x.always) r.push(t('{0} (port {1}) is open to the internet. Databases are safer reachable from this server only.', [x.name, x.port]))
      }
      for (const b of s.blocked) {
        const m = b.value.match(/\/(\d+)$/)
        const bits = m ? Number(m[1]) : null
        if (bits !== null && ((b.value.includes(':') && bits < 32) || (!b.value.includes(':') && bits < 8))) r.push(t('{0} blocks a very large range of addresses.', [b.value]))
      }
      if (!s.saved.enabled) n.push(t('Only the ports in the list stay open. SSH and the panel port ({0}) always stay open.', [always().join(', ')]))
    } else if (s.saved.enabled) {
      r.push(t('Turning the firewall off leaves every port of every service reachable from the internet.'))
    }
    for (const p of s.saved.tcp) {
      if (!s.tcp.includes(p) && services().some((x: any) => x.proto === 'tcp' && x.port === p)) r.push(t('Closing TCP {0} cuts off {1}, which is running.', [p, nameOf('tcp', p) || t('a service')]))
    }
    return { risks: r, notes: n }
  }

  async function apply() {
    s.review = null
    s.busy = true
    try {
      const r = await put('/firewall', { enabled: s.enabled, tcp: [...s.tcp], udp: [...s.udp], blocked: s.blocked.map((b) => ({ ...b })) })
      s.trial = r.trial || 60
      clearInterval(timer)
      timer = window.setInterval(() => {
        s.trial--
        if (s.trial <= 0) {
          clearInterval(timer)
          toast('The new rules were not kept, so the previous ones are back.', 'error')
          load()
        }
      }, 1000)
      await load().catch(() => {})
    } catch (e: any) {
      toast(e.message, 'error')
    } finally {
      s.busy = false
    }
  }

  async function keep() {
    clearInterval(timer)
    s.trial = 0
    if (await attempt(() => post('/firewall/confirm'), 'Firewall rules saved')) await load()
  }
  async function undo() {
    clearInterval(timer)
    s.trial = 0
    if (await attempt(() => post('/firewall/revert'), 'Previous rules are back')) await load()
  }

  const PortCard = (p: { proto: Proto; title: string; none: string }) => (
    <div class="card">
      <h2>{t(p.title)}</h2>
      <div class="row mb-3">
        <For each={groups(s[p.proto])}>
          {(g) => <span class="badge brand">{rangeLabel(g)}<button class="btn ghost sm icon" style={{ height: '18px', width: '18px' }} aria-label={t('Close')} onClick={() => (s[p.proto] = without(s[p.proto], g))}><Icon name="x" size={12} /></button></span>}
        </For>
        <Show when={!s[p.proto].length}><span class="muted small">{t(p.none)}</span></Show>
      </div>
      <form class="row" onSubmit={(e) => { e.preventDefault(); const k = p.proto === 'tcp' ? 'newTcp' : 'newUdp'; addPort(p.proto, s[k]); s[k] = '' }}>
        <input value={p.proto === 'tcp' ? s.newTcp : s.newUdp} onInput={(e) => (p.proto === 'tcp' ? (s.newTcp = e.currentTarget.value) : (s.newUdp = e.currentTarget.value))} inputmode="numeric" placeholder={t('Port or range')} style={{ width: '150px' }} />
        <button class="btn"><Icon name="plus" />{t('Add')}</button>
      </form>
    </div>
  )

  return (
    <>
      <div class="page-head">
        <div><h1>{t('Firewall')}</h1><p>{t('nftables rules for incoming traffic. Outgoing traffic is not filtered.')}</p></div>
        <button class="btn primary" disabled={s.busy || !s.st || !s.st.nft || s.trial > 0} onClick={() => (s.review = risks())}><Show when={s.busy}><span class="spin" /></Show>{t('Apply rules')}</button>
      </div>

      <Show when={s.trial > 0}>
        <div class="note warn trial">
          <div>
            <b>{t('Trying the new rules.')}</b> {t('If this page still works, keep them. Otherwise they undo themselves in {0} s.', [s.trial])}
          </div>
          <div class="row">
            <button class="btn sm primary" onClick={keep}><Icon name="check" size={15} />{t('Keep these rules')}</button>
            <button class="btn sm" onClick={undo}>{t('Undo now')}</button>
          </div>
        </div>
      </Show>

      <Show when={s.st}>
        {(st) => (
          <>
            <Switch>
              <Match when={!st().nft}><div class="note bad">{t('nftables is not installed on this server.')}</div></Match>
              <Match when={st().other}><div class="note warn">{t('{0} is active on this server. Turn it off before you use the litePanel firewall.', [st().other])}</div></Match>
            </Switch>

            <div class="stack">
              <div class="card spread">
                <div>
                  <h2 class="m0">{t('Firewall is {0}', [st().active ? t('on') : t('off')])}</h2>
                  <div class="muted small">{t('Always open: TCP {0} (SSH and the panel).', [always().join(', ')])}</div>
                </div>
                <label class="check"><input type="checkbox" checked={s.enabled} onChange={(e) => (s.enabled = e.currentTarget.checked)} />{t('Turn on')}</label>
              </div>

              <div class="card flush">
                <div class="card-head">
                  <h2>{t('Services on this server')}</h2>
                  <Show when={suggested().length}><button class="btn sm" onClick={openSuggested}><Icon name="plus" size={15} />{t('Open the {0} suggested', [suggested().length])}</button></Show>
                </div>
                <div class="table-wrap">
                  <table>
                    <thead><tr><th>{t('Port')}</th><th>{t('Service')}</th><th>{t('Program')}</th><th>{t('From the internet')}</th><th /></tr></thead>
                    <tbody>
                      <For each={services()}>
                        {(x: any) => (
                          <tr>
                            <td class="mono">{x.proto.toUpperCase()} {x.port}</td>
                            <td>{x.name ? t(x.name) : '-'}</td>
                            <td class="mono muted">{x.process}</td>
                            <td>
                              <Switch fallback={<span class="badge bad">{s.enabled ? t('Closed') : t('Closed when the firewall is on')}</span>}>
                                <Match when={x.always}><span class="badge brand">{t('Always open')}</span></Match>
                                <Match when={x.open && x.private}><span class="badge warn">{t('Open (not advised)')}</span></Match>
                                <Match when={x.open}><span class="badge ok">{t('Open')}</span></Match>
                                <Match when={x.private}><span class="badge">{t('Closed (advised)')}</span></Match>
                              </Switch>
                            </td>
                            <td class="actions">
                              <Switch>
                                <Match when={!x.open}><button class="btn sm" onClick={() => open(x.proto, x.port)}>{t('Open')}</button></Match>
                                <Match when={!x.always}><button class="btn sm ghost" onClick={() => (s[x.proto as Proto] = s[x.proto as Proto].filter((p) => p !== x.port))}>{t('Close')}</button></Match>
                              </Switch>
                            </td>
                          </tr>
                        )}
                      </For>
                    </tbody>
                  </table>
                  <Show when={!services().length}><div class="empty">{t('No service listens on a public address.')}</div></Show>
                </div>
              </div>

              <div class="grid g2">
                <PortCard proto="tcp" title="Open TCP ports" none="No extra ports." />
                <PortCard proto="udp" title="Open UDP ports" none="No UDP ports open." />
              </div>

              <div class="card flush">
                <div class="card-head"><h2>{t('Blocked IP addresses')}</h2><span class="muted small">{t('Single addresses or ranges like 203.0.113.0/24')}</span></div>
                <Show when={s.blocked.length}>
                  <table>
                    <tbody>
                      <For each={s.blocked}>
                        {(b, i) => (
                          <tr>
                            <td class="mono">{b.value}</td><td class="muted">{b.note}</td>
                            <td class="actions"><button class="btn sm icon ghost danger" aria-label={t('Remove')} onClick={() => s.blocked.splice(i(), 1)}><Icon name="trash" size={16} /></button></td>
                          </tr>
                        )}
                      </For>
                    </tbody>
                  </table>
                </Show>
                <form class="row" style={{ 'padding-top': '1rem' }} onSubmit={addIp}>
                  <input value={s.newIp} onInput={(e) => (s.newIp = e.currentTarget.value)} placeholder={t('IP or range')} style={{ 'max-width': '220px' }} />
                  <input value={s.newNote} onInput={(e) => (s.newNote = e.currentTarget.value)} placeholder={t('Note (optional)')} style={{ 'max-width': '260px' }} />
                  <button class="btn"><Icon name="plus" />{t('Block')}</button>
                </form>
              </div>
              <p class="muted small">{t('Apply rules shows what changes first. New rules are tried for a minute: keep them, or they undo themselves, so a mistake can never lock you out.')}</p>
            </div>
          </>
        )}
      </Show>

      <Show when={s.review}>
        {(rv) => (
          <Modal title={t('Apply these rules?')} onClose={() => (s.review = null)} foot={<>
            <button class="btn" onClick={() => (s.review = null)}>{t('Cancel')}</button>
            <Show when={suggested().length && s.enabled}><button class="btn" onClick={() => { openSuggested(); s.review = risks() }}>{t('Open the suggested ports')}</button></Show>
            <button class="btn primary" classList={{ danger: rv().risks.length > 0 }} onClick={apply}>{rv().risks.length ? t('Apply anyway') : t('Apply')}</button>
          </>}>
            <div class="form">
              <Show when={rv().risks.length} fallback={<div class="note ok">{t('Nothing running on this server is cut off by these rules.')}</div>}>
                <div class="note bad">
                  <b>{t('Check these first:')}</b>
                  <ul style={{ margin: '6px 0 0', 'padding-left': '18px' }}><For each={rv().risks}>{(r) => <li>{r}</li>}</For></ul>
                </div>
              </Show>
              <For each={rv().notes}>{(n) => <p class="muted m0">{n}</p>}</For>
              <p class="muted small m0">{t('The rules are tried for a minute first. If you lose access, they undo themselves.')}</p>
            </div>
          </Modal>
        )}
      </Show>
    </>
  )
}
