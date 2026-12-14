import { createSignal, For, onMount, Show } from 'solid-js'
import { session, get, date } from '../api'
import { t } from '../i18n'

const label = (a: string) => a.replace(/_/g, ' ')

export default function Audit() {
  const [list, setList] = createSignal<any[]>([])
  const [q, setQ] = createSignal('')
  const [more, setMore] = createSignal(false)

  async function load(append = false) {
    const l = list()
    const before = append && l.length ? l[l.length - 1].id : ''
    const rows = await get(`/audit?q=${encodeURIComponent(q())}${before ? '&before=' + before : ''}`)
    setList(append ? [...l, ...rows] : rows)
    setMore(rows.length === 100)
  }
  onMount(() => load())

  return (
    <>
      <div class="page-head">
        <div><h1>{t('Activity')}</h1><p>{session.user?.role === 'admin' ? t('Everything done in the panel.') : t('What you and your accounts did in the panel.')}</p></div>
      </div>
      <div class="card flush">
        <div class="card-head">
          <form class="row" onSubmit={(e) => { e.preventDefault(); load() }}><input value={q()} onInput={(e) => setQ(e.currentTarget.value)} class="search" placeholder={t('Search by user, action or IP')} /></form>
        </div>
        <div class="table-wrap">
          <table>
            <thead><tr><th>{t('When')}</th><th>{t('Who')}</th><th>{t('Action')}</th><th>{t('Target')}</th><th>{t('IP')}</th></tr></thead>
            <tbody>
              <For each={list()}>
                {(a) => (
                  <tr>
                    <td class="muted small" style={{ 'white-space': 'nowrap' }}>{date(a.ts)}</td>
                    <td><b>{a.actor}</b><Show when={a.as_user}><span class="muted small"> {t('as {0}', [a.as_user])}</span></Show></td>
                    <td>{t(label(a.action))}</td>
                    <td>{a.target}</td>
                    <td class="mono muted">{a.ip}</td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
          <Show when={!list().length}><div class="empty">{t('Nothing yet.')}</div></Show>
        </div>
      </div>
      <Show when={more()}><div class="mt-3"><button class="btn" onClick={() => load(true)}>{t('Load more')}</button></div></Show>
    </>
  )
}
