import { For } from 'solid-js'
import { lang, t } from '../i18n'

// Ticked = the account (or package) gets it. Features off above (the package, the
// reseller, the person creating it) are shown off and can't be ticked.
export default function FeaturePicker(props: { features: any[]; locked?: string[]; value: string[]; onChange: (v: string[]) => void }) {
  const locked = () => new Set(props.locked || [])
  function toggle(id: string, on: boolean) {
    const off = new Set(props.value)
    if (on) off.delete(id)
    else off.add(id)
    props.onChange([...off].sort())
  }
  const label = (f: any) => f.translations?.[lang]?.[f.name] || f.name
  return (
    <div class="checks">
      <For each={props.features}>
        {(f) => (
          <label class="check" title={locked().has(f.id) ? t('Not available from above') : ''}>
            <input
              type="checkbox"
              checked={!locked().has(f.id) && !props.value.includes(f.id)}
              disabled={locked().has(f.id)}
              onChange={(e) => toggle(f.id, e.currentTarget.checked)}
            />
            {t(label(f))}
          </label>
        )}
      </For>
    </div>
  )
}
