import { For, Match, onMount, Show, Switch } from 'solid-js'
import { createMutable } from 'solid-js/store'
import { useNavigate, useParams } from '@solidjs/router'
import Icon from '../components/Icon'
import FeatureIcon from '../components/FeatureIcon'
import Modal from '../components/Modal'
import { get, post, put, attempt, confirmAction, toast, waitTask, date, num } from '../api'
import { learn, t, tLines } from '../i18n'

// Actions that only show something run without asking; every other one asks first.
const READONLY = /^(list|info|logs?|key|status|queue|show|view)$/

export default function AddonDetail() {
  const params = useParams()
  return <Show when={params.id} keyed>{(id) => <Detail id={id} />}</Show>
}

function Detail(props: { id: string }) {
  const navigate = useNavigate()
  const id = props.id
  const s = createMutable({
    a: null as any,
    loaded: false,
    form: {} as Record<string, any>,
    busy: '',
    out: null as { title: string; text: string; ok: boolean } | null,
  })

  async function load() {
    const list = await get('/addons')
    learn(list)
    s.a = list.find((x: any) => x.id === id) || null
    s.loaded = true
    if (!s.a) return
    const f: Record<string, any> = {}
    for (const x of s.a.settings_schema) {
      const v = s.a.settings[x.key]
      f[x.key] = x.type === 'password' ? '' : v ?? x.default ?? (x.type === 'bool' ? false : '')
    }
    s.form = f
  }
  onMount(load)

  const schema = (): any[] => s.a?.settings_schema || []

  async function toggle() {
    const on = !s.a.enabled
    if (!on && !(await confirmAction('Turn off addon', t('Turn off {0}? It stops reacting to accounts and domains.', [s.a.name]), 'Turn off'))) return
    s.busy = 'toggle'
    await attempt(() => post(`/addons/${id}/enable`, { enabled: on }), on ? 'Addon turned on' : 'Addon turned off')
    s.busy = ''
    load()
  }

  async function save(e: Event) {
    e.preventDefault()
    s.busy = 'save'
    let r: any
    const okd = await attempt(async () => (r = await put(`/addons/${id}/settings`, { settings: { ...s.form } })), 'Settings saved and applied')
    s.busy = ''
    if (okd) {
      if (r.log) s.out = { title: 'Settings applied', text: r.log, ok: true }
      load()
    }
  }

  async function run(act: any) {
    if (!READONLY.test(act.id) && !(await confirmAction(act.label, act.confirm || t('Run "{0}"? It changes this server.', [t(act.label)]), act.label))) return
    s.busy = act.id
    let r: any
    const okd = await attempt(async () => (r = await post(`/addons/${id}/actions/${act.id}`)))
    s.busy = ''
    if (okd) s.out = { title: act.label, text: r.output || 'Done. No output.', ok: r.ok }
  }

  async function remove() {
    if (!(await confirmAction('Remove addon', t('Remove {0}? Its uninstall script runs and its files are deleted.', [s.a.name]), 'Remove'))) return
    s.busy = 'remove'
    let r: any
    if (!(await attempt(async () => (r = await post(`/addons/${id}/uninstall`))))) return (s.busy = '')
    const job = await waitTask(r.task)
    s.busy = ''
    if (job.status === 'done') {
      toast(t('{0} was removed', [s.a.name]))
      navigate('/addons')
    } else s.out = { title: 'Removal failed', text: job.log, ok: false }
  }

  const Field = (p: { x: any }) => {
    const x = p.x
    const set = (v: any) => (s.form[x.key] = v)
    return (
      <Show when={x.type !== 'bool'} fallback={<label class="check"><input type="checkbox" checked={!!s.form[x.key]} onChange={(e) => set(e.currentTarget.checked)} />{t(x.label)}</label>}>
        <label class="field"><span>{t(x.label)}</span>
          <Switch fallback={<input value={s.form[x.key] ?? ''} onInput={(e) => set(e.currentTarget.value)} required={x.required} />}>
            <Match when={x.type === 'select'}>
              <select onChange={(e) => set(e.currentTarget.value)}><For each={x.options}>{(o: string) => <option value={o} selected={s.form[x.key] === o}>{t(o)}</option>}</For></select>
            </Match>
            <Match when={x.type === 'number'}><input value={s.form[x.key] ?? ''} onInput={(e) => set(num(e.currentTarget.value))} type="number" min={x.min} max={x.max} required={x.required} step="any" /></Match>
            <Match when={x.type === 'password'}><input value={s.form[x.key] ?? ''} onInput={(e) => set(e.currentTarget.value)} type="password" autocomplete="new-password" placeholder={s.a.settings[x.key] ? t('Saved. Leave empty to keep.') : ''} /></Match>
          </Switch>
          <Show when={x.help}><small>{t(x.help)}</small></Show>
        </label>
      </Show>
    )
  }

  return (
    <>
      <Show when={s.a} fallback={<Show when={s.loaded}><div class="card empty">{t('This addon is not installed.')} <a href="/addons">{t('Back to addons')}</a></div></Show>}>
        {(a) => (
          <>
            <div class="page-head">
              <div>
                <div class="row"><FeatureIcon look={{ logo: a().logo, icon: 'puzzle', color: '#8250df' }} size={32} /><h1>{t(a().name)}</h1>
                  <span class={`badge ${a().enabled ? 'ok' : ''}`}>{a().enabled ? t('On') : t('Off')}</span></div>
                <p>{t(a().description)}</p>
                <p class="small">{t('Version {0}', [a().version])}{a().author ? ' ' + t('· by {0}', [a().author]) : ''} {t('· installed {0}', [date(a().installed_at)])}<Show when={a().homepage}> · <a href={a().homepage} target="_blank" rel="noopener">{t('Website')}</a></Show></p>
              </div>
              <div class="row">
                <button class="btn" disabled={!!s.busy} onClick={toggle}><Icon name="power" />{a().enabled ? t('Turn off') : t('Turn on')}</button>
                <button class="btn danger" disabled={!!s.busy} onClick={remove}><Show when={s.busy === 'remove'} fallback={<Icon name="trash" />}><span class="spin" /></Show>{t('Remove')}</button>
              </div>
            </div>

            <div class="grid g2">
              <Show when={schema().length}>
                <form class="card form" onSubmit={save}>
                  <h2>{t('Settings')}</h2>
                  <For each={schema()}>{(x) => <Field x={x} />}</For>
                  <div><button class="btn primary" disabled={!!s.busy}><Show when={s.busy === 'save'}><span class="spin" /></Show>{t('Save and apply')}</button></div>
                </form>
              </Show>

              <div class="stack">
                <Show when={a().services.length}>
                  <div class="card">
                    <h2>{t('Services')}</h2>
                    <For each={a().services}>
                      {(sv: any) => (
                        <div class="spread" style={{ padding: '6px 0' }}>
                          <span class="row mono gap-2"><span class="dot" classList={{ ok: sv.active === 'active', bad: sv.active === 'failed' }} />{sv.unit}</span>
                          <span class="muted small">{sv.active}</span>
                        </div>
                      )}
                    </For>
                  </div>
                </Show>
                <Show when={a().actions.length}>
                  <div class="card">
                    <h2>{t('Actions')}</h2>
                    <div class="row">
                      <For each={a().actions}>
                        {(act: any) => <button class="btn" classList={{ danger: !!act.danger }} disabled={!!s.busy} onClick={() => run(act)}><Show when={s.busy === act.id}><span class="spin" /></Show>{t(act.label)}</button>}
                      </For>
                    </div>
                  </div>
                </Show>
                <div class="card">
                  <h2>{t('What it does')}</h2>
                  <Show when={a().permissions.length}><ul style={{ margin: '0 0 10px', 'padding-left': '18px' }}><For each={a().permissions}>{(p: string) => <li>{t(p)}</li>}</For></ul></Show>
                  <Show when={a().hooks.length} fallback={<div class="muted small">{t('Does not react to account or domain changes.')}</div>}>
                    <div class="muted small">{t('Reacts to: {0}', [a().hooks.join(', ')])}</div>
                  </Show>
                </div>
              </div>
            </div>
          </>
        )}
      </Show>

      <Show when={s.out}>
        {(o) => (
          <Modal title={o().title} wide onClose={() => (s.out = null)}>
            <Show when={!o().ok}><div class="note bad mb-3">{t('The script reported an error.')}</div></Show>
            <pre>{tLines(o().text)}</pre>
          </Modal>
        )}
      </Show>
    </>
  )
}
