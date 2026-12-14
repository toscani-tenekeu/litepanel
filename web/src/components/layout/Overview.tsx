import type { JSX } from 'solid-js'

// A main view: a rail of key information on the left, the tools on the right.
// On narrow screens the rail goes first, above the tools.
export default function Overview(props: { rail?: JSX.Element; children?: JSX.Element }) {
  return (
    <div class="ov">
      <aside class="ov-rail">{props.rail}</aside>
      <section class="ov-stage">{props.children}</section>
    </div>
  )
}
