import { createMemo, For, Match, onMount, Show, Switch } from 'solid-js'
import { createMutable } from 'solid-js/store'
import { useParams, useSearchParams } from '@solidjs/router'
import Icon from '../components/Icon'
import FeatureIcon from '../components/FeatureIcon'
import BrandIcon from '../components/BrandIcon'
import Modal from '../components/Modal'
import { lookFor } from '../look'
import { logoFor } from '../logos'
import { session, get, post, del, attempt, confirmAction, loadSession, toast, copy, num } from '../api'
import { t, tLines } from '../i18n'

// Short state words get a coloured dot (running, stopped, failed...).
const OK = /^(running|active|on|online|enabled|up|valid|ok|healthy|started)$/i
const BAD = /^(failed|error|down|expired|invalid|unhealthy|crashed)$/i
const OFF = /^(stopped|exited|inactive|off|disabled|paused|frozen|dead|offline)$/i
const tone = (v: any) => (typeof v !== 'string' ? '' : OK.test(v) ? 'ok' : BAD.test(v) ? 'bad' : OFF.test(v) ? 'off' : '')
// Cell words (Running, Expiring...) use the addon's translations; colour still keys off the English value.
const cell = (v: any) => (typeof v === 'string' ? t(v) : (v ?? ''))
// Web addresses open in a new tab; a page may lift one up as its main button.
const isUrl = (v: any) => typeof v === 'string' && /^https?:\/\/\S+$/.test(v)
// Actions that only show something run without asking; every other one asks first.
const READONLY = /^(list|info|logs?|key|status|queue|show|view)$/
// An action with "when = key=value" shows only on rows where that field has that value.
const shows = (a: any, r: any) => {
  if (!a.when) return true
  const i = a.when.indexOf('=')
  return i > 0 && String(r[a.when.slice(0, i)] ?? '') === a.when.slice(i + 1)
}
// A row belongs to a domain when a domain field equals it, or any value equals it, ends with .name or @name.
const inDomain = (r: any, d: string) => {
  if (r.domain != null && String(r.domain) === d) return true
  return Object.values(r).some((v) => {
    if (typeof v !== 'string') return false
    const x = v.replace(/\.$/, '').toLowerCase()
    return x === d || x.endsWith(`.${d}`) || x.endsWith(`@${d}`)
  })
}
const first = (v: any) => String(v || '').split(' ')[0]

type Form = { title: string; fields: any[]; values: Record<string, any>; submit: (v: any) => Promise<any> }

// A page an addon offers to hosting accounts, drawn from its manifest:
// a table, a create form and row actions. It is drawn again for each addon page.
export default function AddonPage() {
  const params = useParams()
  return <Show when={`${params.addon}/${params.res}`} keyed>{(_k) => <Page addon={params.addon!} res={params.res!} />}</Show>
}

function Page(props: { addon: string; res: string }) {
  const { addon, res } = props
  const base = `/pages/${addon}/${res}`
  const [query, setQuery] = useSearchParams()
  const page = createMemo(() => session.pages.find((p: any) => p.addon === addon && p.id === res))
  const s = createMutable({
    rows: [] as any[],
    loading: true,
    error: '',
    form: null as Form | null,
    busy: false,
    message: '',
    acting: '',
  })

  // The domain this page was opened from (?domain=), the search and the sort; all kept in the URL.
  const ctx = () => String(query.domain || '')
  const q = () => String(query.q || '')
  const sort = () => String(query.sort || '')
  const desc = () => query.dir === 'desc'
  const setSort = (k: string, d: boolean) => setQuery({ sort: k || undefined, dir: k && d ? 'desc' : undefined }, { replace: true })
  const sortBy = (k: string) => (sort() === k ? setSort(k, !desc()) : setSort(k, false))

  const shown = createMemo(() => {
    let l = s.rows || []
    if (ctx()) l = l.filter((r) => inDomain(r, ctx().toLowerCase()))
    const n = q().trim().toLowerCase()
    if (n) l = l.filter((r) => (page()?.columns || []).some((c: any) => String(r[c.key] ?? '').toLowerCase().includes(n)))
    const k = sort()
    if (k) l = [...l].sort((a, b) => String(a[k] ?? '').localeCompare(String(b[k] ?? ''), undefined, { numeric: true }) * (desc() ? -1 : 1))
    return l
  })
  const openUrl = () => {
    const k = page()?.open?.key
    const v = k && s.rows?.[0]?.[k]
    return isUrl(v) ? v : ''
  }

  async function load() {
    s.loading = true
    s.error = ''
    try {
      s.rows = await get(base)
    } catch (e: any) {
      s.error = e.message
    } finally {
      s.loading = false
    }
  }
  onMount(async () => {
    if (!page()) await loadSession()
    load()
  })

  function defaults(fields: any[]) {
    const v: Record<string, any> = {}
    const domains = page()?.domains
    for (const f of fields) v[f.key] = f.default ?? (f.type === 'bool' ? false : f.type === 'domain' ? (ctx() && domains?.includes(ctx()) ? ctx() : domains?.[0] ?? '') : '')
    return v
  }
  const done = (r: any) => {
    if (r?.message) s.message = r.message
    load()
  }

  async function openCreate() {
    const p = page()
    if (!p.fields?.length) {
      // Nothing to fill in: ask, then run.
      if (p.create_confirm && !(await confirmAction(p.create_label || 'Confirm', p.create_confirm, p.create_label || 'Continue'))) return
      let r: any
      if (await attempt(async () => (r = await post(base, { inputs: {} })))) done(r)
      return
    }
    s.form = { title: p.create_label || 'New', fields: p.fields, values: defaults(p.fields), submit: (v) => post(base, { inputs: v }) }
  }

  async function runAction(row: any, a: any) {
    if (s.acting) return
    s.acting = row.id + '/' + a.id
    try {
      await runAction1(row, a)
    } finally {
      s.acting = ''
    }
  }
  async function runAction1(row: any, a: any) {
    const path = `${base}/${encodeURIComponent(row.id)}/${a.id}`
    // One-click sign-in: the tab opens now (browsers block it later), the address follows.
    if (a.open) {
      const w = window.open('about:blank', '_blank')
      try {
        const r: any = await post(path, { inputs: {} })
        const url = String(r.message || '').trim()
        if (w && /^https?:\/\//.test(url)) w.location.href = url
        else {
          w?.close()
          if (url) toast(url, 'error')
        }
      } catch (e: any) {
        w?.close()
        toast(e.message, 'error')
      }
      return
    }
    if (a.fields?.length) {
      s.form = { title: a.label, fields: a.fields, values: defaults(a.fields), submit: (v) => post(path, { inputs: v }) }
      return
    }
    if (!READONLY.test(a.id) && !(await confirmAction(a.label, a.confirm || t('{0} for {1}?', [t(a.label), row.label || row.name || row.id]), a.label))) return
    let r: any
    if (await attempt(async () => (r = await post(path, { inputs: {} })))) done(r)
  }

  async function submit(e: Event) {
    e.preventDefault()
    const f = s.form
    if (!f) return
    s.busy = true
    let r: any
    const okd = await attempt(async () => (r = await f.submit({ ...f.values })))
    s.busy = false
    if (okd) {
      s.form = null
      done(r)
    }
  }

  async function remove(row: any) {
    const text = page().delete_confirm || t('Delete {0}? This cannot be undone.', [row.label || row.id])
    if (!(await confirmAction('Delete', text, 'Delete'))) return
    let r: any
    if (await attempt(async () => (r = await del(`${base}/${encodeURIComponent(row.id)}`)), 'Deleted')) done(r)
  }

  const Cell = (p: { r: any; c: any; i: number }) => {
    const v = () => p.r[p.c.key]
    const strong = (x: any) => (p.i === 0 ? <b>{x}</b> : <>{x}</>)
    return (
      <>
        <Switch fallback={strong(cell(v()))}>
          <Match when={p.c.logo && logoFor(first(v()))}>
            <span class="row gap-2 nowrap"><BrandIcon name={first(v())} size={18} />{strong(v())}</span>
          </Match>
          <Match when={tone(v())}><span class={`badge ${tone(v())}`}>{t(v())}</span></Match>
          <Match when={isUrl(v())}><a href={v()} target="_blank" rel="noopener" class="ext-link">{v()}<Icon name="external" size={14} /></a></Match>
        </Switch>
        <Show when={p.c.copy && v()}><button class="btn sm icon ghost copy-btn" title={t('Copy')} onClick={() => copy(String(v()))}><Icon name="copy" size={14} /></button></Show>
      </>
    )
  }

  const Field = (p: { f: any; values: Record<string, any> }) => {
    const f = p.f
    const set = (v: any) => (p.values[f.key] = v)
    const val = () => p.values[f.key]
    const choose = (opts: string[], label: (o: string) => string) => (
      <select required={f.required} onChange={(e) => set(e.currentTarget.value)}>
        <option value="" disabled hidden selected={!val()} />
        <For each={opts}>{(o) => <option value={o} selected={val() === o}>{label(o)}</option>}</For>
      </select>
    )
    return (
      <Show when={f.type !== 'bool'} fallback={<label class="check"><input type="checkbox" checked={!!val()} onChange={(e) => set(e.currentTarget.checked)} />{t(f.label)}</label>}>
        <label class="field"><span>{t(f.label)}</span>
          <Switch fallback={<input value={val() ?? ''} onInput={(e) => set(e.currentTarget.value)} required={f.required} placeholder={f.placeholder} maxlength={f.max_length || 255} />}>
            <Match when={f.type === 'select'}>{choose(f.options || [], (o) => t(o))}</Match>
            <Match when={f.type === 'domain'}>{choose(page()?.domains || [], (o) => o)}</Match>
            <Match when={f.type === 'textarea'}><textarea value={val() ?? ''} onInput={(e) => set(e.currentTarget.value)} required={f.required} placeholder={f.placeholder} rows="14" class="mono" spellcheck={false} /></Match>
            <Match when={f.type === 'number'}><input value={val() ?? ''} onInput={(e) => set(num(e.currentTarget.value))} type="number" min={f.min} max={f.max} required={f.required} /></Match>
            <Match when={f.type === 'password'}><input value={val() ?? ''} onInput={(e) => set(e.currentTarget.value)} type="password" autocomplete="new-password" required={f.required} placeholder={f.placeholder} /></Match>
          </Switch>
          <Show when={f.help}><small>{t(f.help)}</small></Show>
        </label>
      </Show>
    )
  }

  const CreateButton = () => <button class="btn primary" onClick={openCreate}><Icon name="plus" />{t(page().create_label || 'New')}</button>

  return (
    <>
      <Show when={page()} fallback={<div class="card empty">{t('This page is not available. The addon may have been turned off.')}</div>}>
        {(p) => (
          <>
            <div class="page-head">
              <div class="row" style={{ gap: '14px', 'flex-wrap': 'nowrap', 'align-items': 'flex-start' }}>
                <span class="mt-1"><FeatureIcon look={lookFor(`${p().addon}/${p().id}`, p().icon || 'puzzle', p().logo)} size={34} /></span>
                <div><h1>{t(p().label)}</h1><p>{t(p().description)}</p></div>
              </div>
              <div class="row">
                <button class="btn ghost icon" title={t('Refresh')} onClick={load}><Icon name="refresh" /></button>
                <Show when={openUrl()}><a href={openUrl()} target="_blank" rel="noopener" class="btn primary"><Icon name="external" />{t(p().open.label)}</a></Show>
                <Show when={p().can_create}><CreateButton /></Show>
              </div>
            </div>
            <Show when={s.message}>
              <div class="note ok spread mb-4">
                <pre style={{ background: 'none', border: '0', padding: '0', margin: '0', color: 'inherit' }}>{tLines(s.message)}</pre>
                <div class="row nowrap">
                  <button class="btn sm ghost icon" title={t('Copy')} aria-label={t('Copy')} onClick={() => copy(s.message)}><Icon name="copy" size={14} /></button>
                  <button class="btn sm ghost icon" aria-label={t('Close')} onClick={() => (s.message = '')}><Icon name="x" size={14} /></button>
                </div>
              </div>
            </Show>
            <div class="row mb-4">
              <input value={q()} onInput={(e) => setQuery({ q: e.currentTarget.value || undefined }, { replace: true })} class="search" type="search" placeholder={t('Search')} aria-label={t('Search')} />
              <Show when={ctx()}>
                <span class="badge brand">{t('Showing {0}', [ctx()])} · <a href="#" onClick={(e) => { e.preventDefault(); setQuery({ domain: undefined }, { replace: true }) }}>{t('Show all')}</a></span>
              </Show>
            </div>
            <div class="card flush">
              <Show when={s.error}><div class="note bad" style={{ margin: '14px 18px' }}>{tLines(s.error)}</div></Show>
              <div class="table-wrap">
                <table>
                  <thead>
                    <tr>
                      <For each={p().columns}>
                        {(c: any) => (
                          <th class="pointer" aria-sort={sort() === c.key ? (desc() ? 'descending' : 'ascending') : 'none'} onClick={() => sortBy(c.key)}>
                            {t(c.label)}<Show when={sort() === c.key}><Icon name="chevron" size={14} class={desc() ? 'sort-ico' : 'sort-ico up'} /></Show>
                          </th>
                        )}
                      </For>
                      <th />
                    </tr>
                  </thead>
                  <tbody>
                    <For each={shown()}>
                      {(r) => (
                        <tr>
                          <For each={p().columns}>
                            {(c: any, i) => (
                              <td classList={{ mono: i() > 0 && String(r[c.key] ?? '').length > 24, long: String(r[c.key] ?? '').length > 60 }}><Cell r={r} c={c} i={i()} /></td>
                            )}
                          </For>
                          <td class="actions">
                            <Show when={p().addon === 'vps'}><a class="btn sm primary" href={`/terminal?target=vps:${r.id}`}><Icon name="terminal" size={15} />{t('Console')}</a></Show>
                            <For each={p().row_actions.filter((x: any) => shows(x, r))}>
                              {(a: any) => (
                                <button class="btn sm" classList={{ danger: a.danger, icon: !!a.icon, ghost: !!a.icon }} disabled={!!s.acting} title={t(a.label)} aria-label={t(a.label)} onClick={() => runAction(r, a)}>
                                  <Switch fallback={t(a.label)}>
                                    <Match when={s.acting === r.id + '/' + a.id}><span class="spin" /></Match>
                                    <Match when={a.icon}><Icon name={a.icon} size={16} /></Match>
                                  </Switch>
                                </button>
                              )}
                            </For>
                            <Show when={p().can_delete && r.deletable !== false}><button class="btn sm ghost icon danger" title={t('Delete')} onClick={() => remove(r)}><Icon name="trash" size={15} /></button></Show>
                          </td>
                        </tr>
                      )}
                    </For>
                  </tbody>
                </table>
                <Switch>
                  <Match when={s.loading}><div class="empty"><span class="spin" /></div></Match>
                  <Match when={!shown().length && !s.error}>
                    <div class="empty">
                      {s.rows.length ? t('Nothing matches.') : t('Nothing here yet.')}
                      <Show when={!s.rows.length && p().can_create}><div class="mt-3"><CreateButton /></div></Show>
                    </div>
                  </Match>
                </Switch>
              </div>
            </div>
            <p class="muted small">{t('Provided by the {0} addon.', [t(p().addon_name)])}</p>
          </>
        )}
      </Show>

      <Show when={s.form}>
        {(form) => (
          <Modal title={form().title} onClose={() => (s.form = null)} foot={<>
            <button class="btn" onClick={() => (s.form = null)}>{t('Cancel')}</button>
            <button class="btn primary" form="apf" disabled={s.busy}><Show when={s.busy}><span class="spin" /></Show>{t('Save')}</button>
          </>}>
            <form id="apf" class="form" onSubmit={submit}>
              <For each={form().fields}>{(f) => <Field f={f} values={form().values} />}</For>
            </form>
          </Modal>
        )}
      </Show>
    </>
  )
}
