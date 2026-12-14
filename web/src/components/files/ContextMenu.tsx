import { createSignal, For, onCleanup, onMount, Show } from 'solid-js'
import { Portal } from 'solid-js/web'
import Icon from '../Icon'
import { t } from '../../i18n'

// A right-click menu: kept on screen, closes on Escape, outside click or scroll.
export interface MenuItem {
  label?: string
  icon?: string
  keys?: string
  danger?: boolean
  disabled?: boolean
  sep?: boolean
  run?: () => void
}

export default function ContextMenu(props: { x: number; y: number; items: MenuItem[]; onClose: () => void }) {
  let el!: HTMLDivElement
  const [pos, setPos] = createSignal({ left: props.x, top: props.y })
  const close = () => props.onClose()
  function pick(it: MenuItem) {
    if (it.disabled || it.sep) return
    close()
    it.run?.()
  }
  const onKey = (e: KeyboardEvent) => e.key === 'Escape' && close()
  onMount(() => {
    const r = el.getBoundingClientRect()
    setPos({
      left: Math.max(8, Math.min(props.x, window.innerWidth - r.width - 8)),
      top: Math.max(8, Math.min(props.y, window.innerHeight - r.height - 8)),
    })
    el.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus()
    window.addEventListener('keydown', onKey)
    window.addEventListener('resize', close)
    window.addEventListener('scroll', close, true)
  })
  onCleanup(() => {
    window.removeEventListener('keydown', onKey)
    window.removeEventListener('resize', close)
    window.removeEventListener('scroll', close, true)
  })
  return (
    <Portal>
      <div class="ctx-scrim" onMouseDown={close} onContextMenu={(e) => { e.preventDefault(); close() }} />
      <div ref={el} class="ctx-menu" role="menu" style={{ left: pos().left + 'px', top: pos().top + 'px' }} onContextMenu={(e) => e.preventDefault()}>
        <For each={props.items}>
          {(it) => (
            <Show when={!it.sep} fallback={<div class="ctx-sep" />}>
              <button role="menuitem" disabled={it.disabled} classList={{ danger: !!it.danger }} onClick={() => pick(it)}>
                <Show when={it.icon} fallback={<span class="ctx-gap" />}><Icon name={it.icon!} size={16} /></Show>
                <span class="grow">{t(it.label || '')}</span>
                <Show when={it.keys}><kbd>{it.keys}</kbd></Show>
              </button>
            </Show>
          )}
        </For>
      </div>
    </Portal>
  )
}
