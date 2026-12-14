// The litePanel logo "Window P" (source files in docs/brand). Squared letters drawn as paths, no font needed.
// variant "full": the wordmark "litePanel"; "mark": the P with its square window, alone.
// size: the height in px. tone "white": for a coloured panel (all white).
// plain: the P in white, for a coloured background.
import { Show } from 'solid-js'

export default function Logo(props: { variant?: 'full' | 'mark'; size?: number; plain?: boolean; tone?: 'auto' | 'white'; class?: string }) {
  const full = () => props.variant === 'full'
  const white = () => props.tone === 'white'
  const size = () => props.size ?? 28
  // the letters follow --text, the P follows --logo-p (the custom colour when one is set)
  const text = () => (white() ? 'var(--side-text)' : 'var(--text)')
  const p = () => (white() ? 'var(--side-text)' : props.plain ? 'var(--white)' : 'var(--logo-p, var(--brand))')
  const box = () => (full() ? { x: 0, y: 5, w: 179, h: 38 } : { x: 4, y: 2, w: 24, h: 28 })
  return (
    <svg width={(size() * box().w) / box().h} height={size()} viewBox={`${box().x} ${box().y} ${box().w} ${box().h}`} class={`logo ${props.class || ''}`} role="img" aria-label="litePanel">
      <Show
        when={full()}
        fallback={<path style={{ fill: p() }} fill-rule="evenodd" d="M4 2H20.5A7.5 7.5 0 0 1 28 9.5V15.5A7.5 7.5 0 0 1 20.5 23H11.5V30H4ZM11.5 8.5V16.5H20V8.5Z" />}
      >
        <g transform="translate(0 2)" fill="none" stroke-width="6">
          <g style={{ stroke: text(), fill: 'none' }}>
            <path d="M3 4V40M14.8 15V40M28.3 8V40M22 18H37" />
            <path d="M42.4 27.5H58.4V22A4 4 0 0 0 54.4 18H46.4A4 4 0 0 0 42.4 22V33A4 4 0 0 0 46.4 37H61.4" />
            <path d="M112.8 22A4 4 0 0 0 108.8 18H100.8A4 4 0 0 0 96.8 22V33A4 4 0 0 0 100.8 37H108.8A4 4 0 0 0 112.8 33M112.8 15V40" />
            <path d="M123 15V40M123 37V22A4 4 0 0 1 127 18H135A4 4 0 0 1 139 22V40" />
            <path d="M149.2 27.5H165.2V22A4 4 0 0 0 161.2 18H153.2A4 4 0 0 0 149.2 22V33A4 4 0 0 0 153.2 37H168.2M175.4 4V40" />
            <rect x="11.2" y="5.1" width="7.2" height="7.2" stroke="none" style={{ fill: text() }} />
          </g>
          <path d="M68.6 40V7H81.6A5 5 0 0 1 86.6 12V20A5 5 0 0 1 81.6 25H68.6" style={{ stroke: p() }} />
        </g>
      </Show>
    </svg>
  )
}
