import { createSignal, onMount, Show } from 'solid-js'
import { useNavigate } from '@solidjs/router'
import { brand, brandLogo, customName, applyBrand } from '../brand'
import Logo from '../components/Logo'
import Icon from '../components/Icon'
import LangSwitch from '../components/LangSwitch'
import { get, post, loadSession } from '../api'
import { t } from '../i18n'

export default function Login() {
  const navigate = useNavigate()
  // The server's branding (set by the admin) on the sign-in page.
  onMount(() => get('/brand/public').then(applyBrand).catch(() => {}))
  const [username, setUsername] = createSignal('')
  const [password, setPassword] = createSignal('')
  const [showPw, setShowPw] = createSignal(false)
  const [code, setCode] = createSignal('')
  const [needCode, setNeedCode] = createSignal(false)
  const [error, setError] = createSignal(new URLSearchParams(location.search).get('sso') === 'expired' ? 'That sign-in link has expired or was already used. Open it again from your billing account, or sign in here.' : '')
  const [busy, setBusy] = createSignal(false)
  let codeInput: HTMLInputElement | undefined

  async function submit(e: Event) {
    e.preventDefault()
    setError('')
    setBusy(true)
    try {
      const r = await post('/auth/login', { username: username(), password: password(), code: code() || undefined })
      if (r.need_code) {
        setNeedCode(true)
        queueMicrotask(() => codeInput?.focus())
        return
      }
      await loadSession()
      navigate('/')
    } catch (e: any) {
      setError(e.message)
    } finally {
      setBusy(false)
    }
  }

  return (
    <div class="signin-page">
      <form class="signin form" onSubmit={submit}>
        <div class="brand">
          <Show when={brandLogo()} fallback={<Show when={customName()} fallback={<Logo variant="full" size={32} />}><Logo />{brand.name}</Show>}>
            <img src={brandLogo()} alt={brand.name || 'litePanel'} class="brand-logo" />
          </Show>
        </div>
        <div><h2>{t('Sign in')}</h2></div>
        <Show when={!needCode()} fallback={
          <label class="field">
            <span>{t('2FA code')}</span>
            <input ref={codeInput} value={code()} onInput={(e) => setCode(e.currentTarget.value)} inputmode="numeric" autocomplete="one-time-code" maxlength="7" required />
            <small>{t('Open your authenticator app and enter the 6-digit code.')}</small>
          </label>
        }>
          <label class="field"><span>{t('Username')}</span><input value={username()} onInput={(e) => setUsername(e.currentTarget.value)} autocomplete="username" autofocus required /></label>
          <label class="field"><span>{t('Password')}</span>
            <span class="pw-wrap">
              <input value={password()} onInput={(e) => setPassword(e.currentTarget.value)} type={showPw() ? 'text' : 'password'} autocomplete="current-password" required />
              <button type="button" class="pw-eye" aria-label={t(showPw() ? 'Hide password' : 'Show password')} title={t(showPw() ? 'Hide password' : 'Show password')} aria-pressed={showPw()} onClick={() => setShowPw(!showPw())}><Icon name={showPw() ? 'eye-off' : 'eye'} /></button>
            </span>
          </label>
        </Show>
        <Show when={error()}><div class="note bad">{t(error())}</div></Show>
        <button class="btn primary" disabled={busy()}>{t('Sign in')}<Show when={busy()} fallback={<Icon name="chevron" />}><span class="spin" /></Show></button>
        <LangSwitch />
      </form>
    </div>
  )
}
