import { For } from 'solid-js'
import Icon from './Icon'
import { isDark, toggleTheme } from '../theme'
import { languages, lang, setLanguage, t, type Lang } from '../i18n'

/** Language and theme buttons under the sign-in and setup forms. */
export default function LangSwitch() {
  return (
    <div class="lang-switch">
      <For each={Object.entries(languages)}>
        {([c, name]) => <button type="button" class="btn ghost sm" classList={{ on: c === lang }} onClick={() => c !== lang && setLanguage(c as Lang)}>{name}</button>}
      </For>
      <button type="button" class="btn ghost sm icon" onClick={toggleTheme} aria-label={t(isDark() ? 'Light mode' : 'Dark mode')}><Icon name={isDark() ? 'sun' : 'moon'} size={16} /></button>
    </div>
  )
}
