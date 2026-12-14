import { children, onCleanup, onMount, Show, type JSX } from 'solid-js'
import Icon from './Icon'
import { t } from '../i18n'

// A dialog. Esc closes the top one, wherever the focus is; the first field gets the focus.
export default function Modal(props: { title: string; wide?: boolean; onClose: () => void; children?: JSX.Element; foot?: JSX.Element }) {
  let root!: HTMLDivElement
  const foot = children(() => props.foot)
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== 'Escape' || e.defaultPrevented) return
    const all = document.querySelectorAll('.overlay')
    if (all[all.length - 1] === root) props.onClose()
  }
  onMount(() => {
    document.addEventListener('keydown', onKey)
    const f = root.querySelector<HTMLElement>('.modal-body input:not([type=checkbox]):not([type=hidden]), .modal-body select, .modal-body textarea')
    f?.focus()
  })
  onCleanup(() => document.removeEventListener('keydown', onKey))
  return (
    <div ref={root} class="overlay" onMouseDown={(e) => e.target === e.currentTarget && props.onClose()}>
      <div class="modal" classList={{ wide: !!props.wide }} role="dialog" aria-modal="true">
        <div class="modal-head">
          <h2>{t(props.title)}</h2>
          <button class="btn ghost icon sm" onClick={() => props.onClose()} aria-label={t('Close')}><Icon name="x" /></button>
        </div>
        <div class="modal-body">{props.children}</div>
        <Show when={foot.toArray().length}><div class="modal-foot">{foot()}</div></Show>
      </div>
    </div>
)
}
