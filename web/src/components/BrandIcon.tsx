import { Show } from 'solid-js'
import { logoFor } from '../logos'
import { isDark } from '../theme'

// A product's own logo in its own colour. Very dark logos use the text colour on dark
// backgrounds so they stay visible.
// onLight: always on a light background (white squares), so the brand colour stays.
export default function BrandIcon(props: { name: string; size?: number; mono?: boolean; onLight?: boolean }) {
  const logo = () => logoFor(props.name)
  const fill = () => {
    const l = logo()
    if (!l || props.mono) return 'currentColor'
    const n = parseInt(l.hex, 16)
    const lum = (0.299 * ((n >> 16) & 255) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255
    return isDark() && !props.onLight && lum < 0.25 ? 'currentColor' : `#${l.hex}`
  }
  return (
    <Show when={logo()}>
      {(l) => (
        <svg class="brand-icon" width={props.size || 20} height={props.size || 20} viewBox="0 0 24 24" role="img" aria-label={l().title}>
          <path d={l().path} fill={fill()} />
        </svg>
      )}
    </Show>
  )
}
