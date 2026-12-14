import { createSignal, For, Match, onMount, Show, Switch } from 'solid-js'
import Icon from '../components/Icon'
import Modal from '../components/Modal'
import { get, post, attempt, confirmAction, inUrl } from '../api'
import { thumb } from '../theme'
import { t } from '../i18n'
void thumb

export default function Services() {
  const [list, setList] = createSignal<any[]>([])
  const [q, setQ] = createSignal('')
  const [filter, setFilter] = inUrl('filter', 'active', ['active', 'failed', 'all'])
  const [busy, setBusy] = createSignal('')
  const [logs, setLogs] = createSignal<{ unit: string; text: string } | null>(null)

  const load = async () => setList(await get('/services'))
  onMount(load)

  const rows = () =>
    list().filter((s) => (filter() === 'all' || (filter() === 'active' ? s.active === 'active' : s.active === 'failed')) && (!q() || s.unit.includes(q()) || s.description.toLowerCase().includes(q().toLowerCase())))
  const failed = () => list().filter((s) => s.active === 'failed').length

  async function act(s: any, action: string) {
    const Act = action[0].toUpperCase() + action.slice(1)
    // Stopping or disabling ssh can lock everyone out of the server.
    const ssh = /^(ssh|sshd)(\.service|\.socket)?$/.test(s.unit) && ['stop', 'disable'].includes(action)
    const text = ssh ? t('{0} {1}? This may cut off every SSH session and you may not be able to log in again. Make sure you have another way in, such as the console of your hosting provider.', [action, s.unit]) : t('{0} {1}?', [action, s.unit])
    if (!(await confirmAction(t('{0} service', [Act]), text, Act, ssh || undefined))) return
    setBusy(s.unit + action)
    await attempt(() => post(`/services/${encodeURIComponent(s.unit)}/${action}`), t('{0}: {1} done', [s.unit, action]))
    setBusy('')
    load()
  }

  async function showLogs(s: any) {
    setLogs({ unit: s.unit, text: t('Loading…') })
    let text: string
    try {
      text = (await get(`/services/${encodeURIComponent(s.unit)}/logs?lines=300`)).log || t('No log lines.')
    } catch (e: any) {
      text = e.message
    }
    if (logs()?.unit === s.unit) setLogs({ unit: s.unit, text })
  }

  const Btn = (p: { s: any; action: string; icon?: string; label: string; ghost?: boolean }) => (
    <button class={p.ghost ? 'btn sm ghost' : 'btn sm'} disabled={!!busy()} onClick={() => act(p.s, p.action)}><Show when={p.icon}><Icon name={p.icon!} size={14} /></Show>{t(p.label)}</button>
  )

  return (
    <>
      <div class="page-head">
        <div><h1>{t('Services')}</h1><p>{t('systemd services on this server.')}</p></div>
        <button class="btn" onClick={load}><Icon name="refresh" />{t('Refresh')}</button>
      </div>
      <div use:thumb class="tabs">
        <button classList={{ on: filter() === 'active' }} onClick={() => setFilter('active')}>{t('Running')}</button>
        <button classList={{ on: filter() === 'failed' }} onClick={() => setFilter('failed')}>{t('Failed ({0})', [failed()])}</button>
        <button classList={{ on: filter() === 'all' }} onClick={() => setFilter('all')}>{t('All')}</button>
      </div>
      <div class="card flush">
        <div class="card-head"><input value={q()} onInput={(e) => setQ(e.currentTarget.value)} class="search" placeholder={t('Search services')} /><span class="muted small">{t('{0} services', [rows().length])}</span></div>
        <div class="table-wrap">
          <table>
            <thead><tr><th>{t('Service')}</th><th>{t('State')}</th><th>{t('On boot')}</th><th /></tr></thead>
            <tbody>
              <For each={rows()}>
                {(s) => (
                  <tr>
                    <td><b class="mono">{s.unit}</b><div class="muted small">{s.description}</div></td>
                    <td><span class="row" style={{ gap: '6px' }}><span class="dot" classList={{ ok: s.sub === 'running', bad: s.active === 'failed' }} />{t(s.sub)}<Show when={s.active === 'active' && s.sub === 'exited'}><span class="muted small">({t('ran and finished')})</span></Show></span></td>
                    <td><span class={`badge ${s.enabled === 'enabled' ? 'ok' : ''}`}>{s.enabled || '-'}</span></td>
                    <td class="actions">
                      <button class="btn sm ghost" onClick={() => showLogs(s)}><Icon name="file" size={15} />{t('Logs')}</button>
                      {/* running: Restart + Stop. exited (oneshot): Run again. failed: Start, Restart, Reset failed. inactive: Start. */}
                      <Switch>
                        <Match when={s.active === 'active' && s.sub === 'exited'}><Btn s={s} action="restart" icon="refresh" label="Run again" /></Match>
                        <Match when={s.active === 'active'}>
                          <Btn s={s} action="restart" icon="refresh" label="Restart" />
                          <Show when={!s.unit.startsWith('litepanel')}><Btn s={s} action="stop" icon="stop" label="Stop" /></Show>
                        </Match>
                        <Match when={s.active === 'failed'}>
                          <Btn s={s} action="start" icon="play" label="Start" />
                          <Btn s={s} action="restart" icon="refresh" label="Restart" />
                          <Btn s={s} action="reset-failed" label="Reset failed" ghost />
                        </Match>
                        <Match when={s.active === 'inactive'}><Btn s={s} action="start" icon="play" label="Start" /></Match>
                      </Switch>
                      <Switch>
                        <Match when={s.enabled === 'disabled'}><Btn s={s} action="enable" label="Enable" ghost /></Match>
                        <Match when={s.enabled === 'enabled' && !s.unit.startsWith('litepanel')}><Btn s={s} action="disable" label="Disable" ghost /></Match>
                      </Switch>
                    </td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
          <Show when={!rows().length}><div class="empty">{t('No services match.')}</div></Show>
        </div>
      </div>
      <Show when={logs()}>{(l) => <Modal title={l().unit} wide onClose={() => setLogs(null)}><pre>{l().text}</pre></Modal>}</Show>
    </>
  )
}
