import { For, Show } from 'solid-js'
import FeatureIcon from '../FeatureIcon'
import { lookFor } from '../../look'
import { t } from '../../i18n'
import type { NavGroup } from '../../nav'

// The panel's tools in groups, as tiles: a product logo or a coloured icon, the name,
// and a short status when there is one ("3 accounts").
export default function ToolGroups(props: { groups: NavGroup[]; status?: Record<string, string> }) {
  return (
    <div class="tg">
      <For each={props.groups}>
        {(g) => (
          <section class="tg-group">
            <h2 class="tg-title">{t(g.title)}</h2>
            <div class="tg-grid">
              <For each={g.items}>
                {(i) => (
                  <a href={i.to} class="tg-tile">
                    <FeatureIcon look={lookFor(i.key || i.to, i.icon, i.logo)} size={28} />
                    <span class="tg-label">{t(i.label)}</span>
                    <Show when={props.status?.[i.to]}><span class="tg-status">{props.status![i.to]}</span></Show>
                  </a>
                )}
              </For>
            </div>
          </section>
        )}
      </For>
    </div>
  )
}
