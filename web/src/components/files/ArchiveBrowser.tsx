import { createMemo, createSignal, For, Match, onMount, Show, Switch } from 'solid-js'
import Modal from '../Modal'
import FileIcon from './FileIcon'
import { get, post, toast, bytes } from '../../api'
import { t } from '../../i18n'

// What is inside an archive or disk image, with a choice of what to extract.
export default function ArchiveBrowser(props: { path: string; onClose: () => void; onDone: () => void }) {
  const [items, setItems] = createSignal<any[]>([])
  const [more, setMore] = createSignal(false)
  const [loading, setLoading] = createSignal(true)
  const [error, setError] = createSignal('')
  const [picked, setPicked] = createSignal<Set<string>>(new Set())
  const [filter, setFilter] = createSignal('')
  const [busy, setBusy] = createSignal(false)

  onMount(async () => {
    try {
      const r = await get(`/files/archive?path=${encodeURIComponent(props.path)}`)
      setItems(r.items)
      setMore(r.more)
    } catch (e: any) {
      setError(e.message)
    } finally {
      setLoading(false)
    }
  })
  const shown = createMemo(() => (filter() ? items().filter((i) => i.name.toLowerCase().includes(filter().toLowerCase())) : items()))
  const total = () => items().reduce((n, i) => n + (i.dir ? 0 : i.size || 0), 0)
  function toggle(n: string) {
    const s = new Set(picked())
    s.has(n) ? s.delete(n) : s.add(n)
    setPicked(s)
  }
  async function extract(all: boolean) {
    setBusy(true)
    try {
      const r = await post('/files/extract', { path: props.path, entries: all ? [] : [...picked()] })
      toast(t('Extracted to {0}', [r.into]))
      props.onDone()
    } catch (e: any) {
      toast(e.message, 'error')
    } finally {
      setBusy(false)
    }
  }

  return (
    <Modal title={props.path.split('/').pop() || props.path} wide onClose={props.onClose} foot={<>
      <span class="muted small grow">{t('Extracted into a new folder next to the archive, so nothing is overwritten.')}</span>
      <button class="btn" disabled={busy() || !picked().size} onClick={() => extract(false)}>{t('Extract selected ({0})', [picked().size])}</button>
      <button class="btn primary" disabled={busy() || !!error() || loading()} onClick={() => extract(true)}><Show when={busy()}><span class="spin" /></Show>{t('Extract all')}</button>
    </>}>
      <Switch>
        <Match when={loading()}><div class="empty"><span class="spin" /></div></Match>
        <Match when={error()}><div class="note bad">{error()}</div></Match>
        <Match when={true}>
          <div class="row" style={{ 'justify-content': 'space-between', 'margin-bottom': '0.75rem' }}>
            <span class="muted small">{t('{0} items, {1} unpacked', [items().length, bytes(total())])}<Show when={more()}> · {t('showing the first 5000')}</Show></span>
            <input value={filter()} onInput={(e) => setFilter(e.currentTarget.value)} type="search" placeholder={t('Filter')} style={{ width: '14rem' }} />
          </div>
          <div class="table-wrap archive-list">
            <table>
              <tbody>
                <For each={shown()}>
                  {(it) => (
                    <tr class="fx-row" onClick={() => toggle(it.name)}>
                      <td style={{ width: '32px' }}><input type="checkbox" checked={picked().has(it.name)} onClick={(e) => { e.stopPropagation(); toggle(it.name) }} /></td>
                      <td><span class="row gap-2 nowrap"><FileIcon name={it.name} dir={it.dir} size={20} /><span class="mono small">{it.name}</span></span></td>
                      <td class="muted small ta-r">{it.dir ? '' : bytes(it.size)}</td>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
          </div>
        </Match>
      </Switch>
    </Modal>
  )
}
