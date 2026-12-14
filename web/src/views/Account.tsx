import { createEffect, createSignal, For, on } from 'solid-js'
import Icon from '../components/Icon'
import { session, post, attempt, loadSession, date } from '../api'
import { languages, lang, setLanguage, t, type Lang } from '../i18n'
import { isDark, toggleTheme } from '../theme'

// Who you are on this panel, how to reach you, and how the panel looks for you.
export default function Account() {
  const [email, setEmail] = createSignal(session.user?.email || '')
  createEffect(on(() => session.user?.email, (v) => setEmail(v || ''), { defer: true }))
  const [busy, setBusy] = createSignal(false)
  const changed = () => email().trim() !== (session.user?.email || '')
  const roleLabel = () => ({ admin: 'Admin', reseller: 'Reseller', user: 'Hosting account' } as Record<string, string>)[session.user?.role || ''] || ''

  async function saveEmail(e?: Event) {
    e?.preventDefault()
    setBusy(true)
    if (await attempt(() => post('/me/email', { email: email().trim() }), email().trim() ? 'Email saved' : 'Email removed')) await loadSession()
    setBusy(false)
  }

  return (
    <>
      <div class="page-head">
        <div><h1>{t('My account')}</h1><p>{t('Your details and how the panel looks for you. Password and sign-in are under Security.')}</p></div>
        <a href="/security" class="btn"><Icon name="lock" />{t('Security')}</a>
      </div>

      <div class="grid g2 ai-start">
        <div class="card">
          <h2><Icon name="user" /> {t('Profile')}</h2>
          <table class="kv"><tbody>
            <tr><td class="muted">{t('Username')}</td><td><b>{session.user?.username}</b> <span class="muted small">· {t('used to sign in, cannot be changed')}</span></td></tr>
            <tr><td class="muted">{t('Role')}</td><td>{t(roleLabel())}</td></tr>
            <tr><td class="muted">{t('Email')}</td><td>{session.user?.email || t('None yet')}</td></tr>
            <tr><td class="muted">{t('Member since')}</td><td>{date(session.user?.created_at)}</td></tr>
          </tbody></table>

          <form class="form" style={{ 'margin-top': '1.25rem' }} onSubmit={saveEmail}>
            <label class="field">
              <span>{t('Email address')}</span>
              <input value={email()} onInput={(e) => setEmail(e.currentTarget.value)} type="email" placeholder={t('you@example.com')} autocomplete="email" />
              <small>{t('Where the panel sends you notices (alerts, backups, certificates). You never sign in with it.')}</small>
            </label>
            <div class="row">
              <button class="btn primary" disabled={busy() || !changed()}>{busy() && <span class="spin" />}{t(session.user?.email ? 'Change email' : 'Add email')}</button>
              {session.user?.email && !changed() && (
                <button type="button" class="btn ghost" disabled={busy()} onClick={() => { setEmail(''); saveEmail() }}>{t('Remove')}</button>
              )}
            </div>
          </form>
        </div>

        <div class="card form">
          <h2><Icon name="sliders" /> {t('Appearance')}</h2>
          <label class="field">
            <span>{t('Language')}</span>
            <select value={lang} onChange={(e) => setLanguage(e.currentTarget.value as Lang)}>
              <For each={Object.entries(languages)}>{([c, name]) => <option value={c}>{name}</option>}</For>
            </select>
            <small>{t('Saved in this browser. The page reloads in the new language.')}</small>
          </label>
          <div class="field" style={{ display: 'grid', gap: '6px', 'justify-items': 'start' }}>
            <span>{t('Theme')}</span>
            <div class="seg" role="group">
              <button type="button" classList={{ on: !isDark() }} onClick={() => isDark() && toggleTheme()}><Icon name="sun" size={15} /></button>
              <button type="button" classList={{ on: isDark() }} onClick={() => !isDark() && toggleTheme()}><Icon name="moon" size={15} /></button>
            </div>
            <small>{t(isDark() ? 'Dark' : 'Light')} · {t('also in the top bar')}</small>
          </div>
        </div>
      </div>
    </>
  )
}
