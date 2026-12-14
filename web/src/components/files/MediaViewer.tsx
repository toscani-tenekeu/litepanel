import { createSignal, Match, onCleanup, onMount, Show, Switch } from 'solid-js'
import { Portal } from 'solid-js/web'
import Icon from '../Icon'
import { kindOf } from './kinds'
import { t } from '../../i18n'

// Media preview (Media preview addon): images with zoom and next/previous, video and
// audio players, PDF. Files come from /api/files/raw, which serves them sandboxed.
export default function MediaViewer(props: { dir: string; names: string[]; start: string; onClose: () => void; onDownload: (name: string) => void }) {
  const [i, setI] = createSignal(Math.max(0, props.names.indexOf(props.start)))
  const [zoom, setZoom] = createSignal(1)
  const name = () => props.names[i()]
  const kind = () => (name().toLowerCase().endsWith('.pdf') ? 'pdf' : kindOf(name()))
  const src = () => `/api/files/raw?path=${encodeURIComponent(props.dir ? `${props.dir}/${name()}` : name())}`
  const zoomBy = (f: number) => setZoom(Math.min(8, Math.max(0.1, zoom() * f)))

  const go = (d: number) => {
    setI((i() + d + props.names.length) % props.names.length)
    setZoom(1)
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') props.onClose()
    else if (e.key === 'ArrowRight') go(1)
    else if (e.key === 'ArrowLeft') go(-1)
    else if (e.key === '+' || e.key === '=') zoomBy(1.25)
    else if (e.key === '-') zoomBy(1 / 1.25)
    else return
    e.preventDefault()
    e.stopPropagation()
  }
  function wheel(e: WheelEvent) {
    if (kind() !== 'image' || !e.ctrlKey) return
    e.preventDefault()
    zoomBy(e.deltaY < 0 ? 1.1 : 1 / 1.1)
  }
  onMount(() => window.addEventListener('keydown', onKey, true))
  onCleanup(() => window.removeEventListener('keydown', onKey, true))
  const self = (e: MouseEvent) => e.target === e.currentTarget && props.onClose()

  return (
    <Portal>
      <div class="viewer" role="dialog" aria-label={name()} onClick={self}>
        <div class="viewer-bar">
          <span class="viewer-name">{name()}</span>
          <span class="muted small">{i() + 1} / {props.names.length}</span>
          <span class="grow" />
          <Show when={kind() === 'image'}>
            <button class="btn sm ghost icon" title={t('Zoom out')} onClick={() => zoomBy(1 / 1.25)}>−</button>
            <button class="btn sm ghost" style={{ 'min-width': '3.5rem' }} onClick={() => setZoom(1)}>{Math.round(zoom() * 100)}%</button>
            <button class="btn sm ghost icon" title={t('Zoom in')} onClick={() => zoomBy(1.25)}>+</button>
          </Show>
          <button class="btn sm ghost icon" title={t('Download')} onClick={() => props.onDownload(name())}><Icon name="download" size={16} /></button>
          <button class="btn sm ghost icon" title={t('Close')} onClick={() => props.onClose()}><Icon name="x" size={18} /></button>
        </div>
        <div class="viewer-stage" onClick={self} onWheel={wheel}>
          {/* Keyed on the address, so each file gets a fresh player. */}
          <Show when={src()} keyed>
            {(url) => (
              <Switch>
                <Match when={kind() === 'image'}><img src={url} alt={name()} style={{ transform: `scale(${zoom()})` }} draggable={false} /></Match>
                <Match when={kind() === 'video'}><video src={url} controls autoplay playsinline /></Match>
                <Match when={kind() === 'audio'}><div class="viewer-audio"><Icon name="file" size={48} /><b>{name()}</b><audio src={url} controls autoplay /></div></Match>
                <Match when={kind() === 'pdf'}><iframe src={url} class="viewer-pdf" title={name()} /></Match>
              </Switch>
            )}
          </Show>
        </div>
        <Show when={props.names.length > 1}>
          <button class="viewer-nav prev" aria-label={t('Previous')} onClick={() => go(-1)}><Icon class="flip" name="chevron" size={22} /></button>
          <button class="viewer-nav next" aria-label={t('Next')} onClick={() => go(1)}><Icon name="chevron" size={22} /></button>
        </Show>
      </div>
    </Portal>
  )
}
