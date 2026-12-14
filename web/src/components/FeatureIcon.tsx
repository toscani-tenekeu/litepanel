import { Show } from 'solid-js'
import Icon from './Icon'
import BrandIcon from './BrandIcon'
import { logoFor } from '../logos'
import type { Look } from '../look'

// A feature's icon: its product logo, or its coloured icon. "tile" puts it on a small
// square, flat: no shadow.
export default function FeatureIcon(props: { look: Look; size?: number; tile?: boolean; bare?: boolean }) {
  const size = () => props.size || 16
  return (
    <span class="feature-icon" classList={{ tile: !!props.tile }} style={props.tile || props.bare ? { width: `${size() + 8}px`, height: `${size() + 8}px` } : undefined}>
      <Show when={logoFor(props.look.logo)} fallback={<Icon name={props.look.icon} size={size()} color={props.look.color} />}>
        <BrandIcon name={props.look.logo!} size={size()} onLight={props.tile} />
      </Show>
    </span>
  )
}
