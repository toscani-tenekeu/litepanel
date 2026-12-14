import { createSignal, For, onCleanup, onMount, Show } from 'solid-js'
import Modal from '../components/Modal'
import Icon from '../components/Icon'
import { get, post, date, attempt, confirmAction, session, inUrl, copy } from '../api'
import { refreshRunning } from '../tasks'
import { thumb } from '../theme'
import { t } from '../i18n'
void thumb

const cls = (s: string) => (s === 'done' ? 'ok' : s === 'failed' ? 'bad' : s === 'cancelled' ? 'warn' : 'brand')
const live = (x: any) => x.status === 'running' || x.status === 'queued'

// Every long job, its state and how long it took. Running ones can be stopped.
export default function Tasks() {
  const [list, setList] = createSignal<any[]>([])
  const [open, setOpen] = createSignal<any>(null)
  const [filter, setFilter] = inUrl('filter', 'all', ['all', 'failed'])
  const [now, setNow] = createSignal(Date.now() / 1000)
  const isAdmin = () => session.user?.role === 'admin'
  const shownList = () => (filter() === 'failed' ? list().filter((x) => x.status === 'failed') : list())
  const failedCount = () => list().filter((x) => x.status === 'failed').length
  const running = () => list().filter(live).length

  async function load() {
    setList(await get('/tasks'))
    const o = open()
    if (o) setOpen(await get(`/tasks/${o.id}`))
    refreshRunning()
  }
  let timer = 0
  onMount(() => {
    load()
    // Refresh while something runs.
    timer = window.setInterval(() => {
      setNow(Date.now() / 1000)
      if (list().some(live)) load()
    }, 2000)
  })
  onCleanup(() => clearInterval(timer))

  const show = async (x: any) => setOpen(await get(`/tasks/${x.id}`))
  function took(x: any) {
    const end = x.finished_at || now()
    const s = Math.max(0, Math.round(end - x.created_at))
    return s < 60 ? `${s} s` : s < 3600 ? `${Math.floor(s / 60)} min ${s % 60} s` : `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`
  }
  async function stop(job: any) {
    if (!(await confirmAction('Stop task', t('Stop "{0}"? What it was running is stopped at once; a half-done job may need to be run again.', [job.title]), 'Stop'))) return
    if (await attempt(() => post(`/tasks/${job.id}/cancel`), 'Task stopped')) load()
  }

  return (
    <>
      <div class="page-head">
        <div>
          <h1>{t('Tasks')}</h1>
          <p>{running() ? t('{0} running. You can stop any of them.', [running()]) : t('Long jobs such as installs, updates and certificates.')}</p>
        </div>
        <button class="btn" onClick={load}><Icon name="refresh" />{t('Refresh')}</button>
      </div>
      <div use:thumb class="tabs">
        <button classList={{ on: filter() === 'all' }} onClick={() => setFilter('all')}>{t('All')}</button>
        <button classList={{ on: filter() === 'failed' }} onClick={() => setFilter('failed')}>{t('Failed ({0})', [failedCount()])}</button>
      </div>
      <div class="card flush">
        <div class="table-wrap">
          <table>
            <thead><tr><th>{t('Task')}</th><th>{t('Status')}</th><Show when={isAdmin()}><th>{t('Started by')}</th></Show><th>{t('Started')}</th><th>{t('Duration')}</th><th /></tr></thead>
            <tbody>
              <For each={shownList()}>
                {(x) => (
                  <tr class="pointer" onClick={() => show(x)}>
                    <td><b>{x.title}</b></td>
                    <td><span class={`badge ${cls(x.status)}`}><Show when={x.status === 'running'}><span class="spin" style={{ width: '10px', height: '10px' }} /></Show>{t(x.status)}</span></td>
                    <Show when={isAdmin()}><td>{x.created_by}</td></Show>
                    <td class="muted small">{date(x.created_at)}</td>
                    <td class="muted small">{took(x)}</td>
                    <td class="actions">
                      <Show when={live(x)}><button class="btn sm danger" onClick={(e) => { e.stopPropagation(); stop(x) }}><Icon name="stop" size={15} />{t('Stop')}</button></Show>
                    </td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
          <Show when={!shownList().length}><div class="empty">{list().length ? t('No failed task.') : t('No tasks yet.')}</div></Show>
        </div>
      </div>
      <Show when={open()}>
        {(o) => (
          <Modal title={o().title} wide onClose={() => setOpen(null)} foot={<>
            <Show when={o().log}><button class="btn" onClick={() => copy(o().log)}><Icon name="copy" />{t('Copy log')}</button></Show>
            <Show when={o().status === 'running'}><button class="btn danger" onClick={() => stop(o())}><Icon name="stop" />{t('Stop')}</button></Show>
          </>}>
            <p class="row"><span class={`badge ${cls(o().status)}`}>{t(o().status)}</span><span class="muted small">{took(o())}</span></p>
            <pre>{o().log || (o().status === 'running' ? t('Running… the output shows when it ends.') : t('No output.'))}</pre>
          </Modal>
        )}
      </Show>
    </>
  )
}
