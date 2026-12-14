import { createSignal, For, Match, onMount, Show, Switch } from 'solid-js'
import { createMutable } from 'solid-js/store'
import Icon from '../components/Icon'
import Modal from '../components/Modal'
import { session, get, post, del, attempt, loadSession, confirmAction, date, ago } from '../api'
import { thumb } from '../theme'
import { t } from '../i18n'
void thumb

const TABS = [['password', 'Password'], ['2fa', 'Two-factor'], ['sessions', 'Sessions'], ['tokens', 'API tokens']] as const

export default function Security() {
  const [tab, setTab] = createSignal('password')
  const s = createMutable({
    cur: '',
    pw: '',
    pw2: '',
    setup: null as any,
    code: '',
    offPw: '',
    sessions: [] as any[],
    tokens: [] as any[],
    tokName: '',
    tokScope: 'read',
    newToken: '',
  })

  async function loadLists() {
    const [a, b] = await Promise.all([get('/me/sessions'), get('/me/tokens')])
    s.sessions = a
    s.tokens = b
  }
  onMount(loadLists)

  async function changePw(e: Event) {
    e.preventDefault()
    if (s.pw !== s.pw2) return attempt(() => Promise.reject(new Error('The new passwords do not match')))
    if (!(await confirmAction('Change password', 'Change your password? You stay signed in here; every other session is signed out.', 'Change'))) return
    if (await attempt(() => post('/me/password', { current: s.cur, new: s.pw }), 'Password changed. Other sessions were signed out.')) {
      s.cur = s.pw = s.pw2 = ''
      loadLists()
    }
  }

  const startTotp = () => attempt(async () => (s.setup = await post('/me/totp/setup')))
  async function enableTotp(e: Event) {
    e.preventDefault()
    if (await attempt(() => post('/me/totp/enable', { code: s.code }), '2FA is on')) {
      s.setup = null
      s.code = ''
      loadSession()
    }
  }
  async function disableTotp(e: Event) {
    e.preventDefault()
    if (!(await confirmAction('Turn off 2FA', 'Turn off two-factor sign-in? Your account is then protected by its password only.', 'Turn off'))) return
    if (await attempt(() => post('/me/totp/disable', { password: s.offPw }), '2FA is off')) {
      s.offPw = ''
      loadSession()
    }
  }

  async function revoke(x: any) {
    if (!(await confirmAction('Sign out this session', t('Sign out {0} ({1})? It has to sign in again.', [x.user_agent || 'this device', x.ip]), 'Sign out'))) return
    if (await attempt(() => del(`/me/sessions/${x.id}`), 'Session signed out')) loadLists()
  }

  async function createToken(e: Event) {
    e.preventDefault()
    let r: any
    if (await attempt(async () => (r = await post('/me/tokens', { name: s.tokName, scope: s.tokScope })))) {
      s.newToken = r.token
      s.tokName = ''
      loadLists()
    }
  }
  async function deleteToken(tk: any) {
    if (!(await confirmAction('Delete token', t('Delete the token {0}? Anything using it stops working.', [tk.name]), 'Delete'))) return
    if (await attempt(() => del(`/me/tokens/${tk.id}`), 'Token deleted')) loadLists()
  }

  const Pw = (p: { label: string; key: 'cur' | 'pw' | 'pw2' | 'offPw'; auto: string; min?: boolean; hint?: string }) => (
    <label class="field"><span>{t(p.label)}</span><input value={s[p.key]} onInput={(e) => (s[p.key] = e.currentTarget.value)} type="password" autocomplete={p.auto} minlength={p.min ? 10 : undefined} required /><Show when={p.hint}><small>{t(p.hint!)}</small></Show></label>
  )

  return (
    <>
      <div class="page-head"><div><h1>{t('Security')}</h1><p>{t('Password, two-factor sign-in, where you are signed in, and API tokens for {0}.', [session.user?.username])}</p></div></div>
      <div use:thumb class="tabs">
        <For each={TABS}>{([k, l]) => <button classList={{ on: tab() === k }} onClick={() => setTab(k)}>{t(l)}</button>}</For>
      </div>

      <Switch>
        <Match when={tab() === 'password'}>
          <div class="grid g2 ai-start">
            <form class="card form" onSubmit={changePw}>
              <h2>{t('Change password')}</h2>
              <Pw label="Current password" key="cur" auto="current-password" />
              <Pw label="New password" key="pw" auto="new-password" min hint="At least 10 characters." />
              <Pw label="New password again" key="pw2" auto="new-password" min />
              <div><button class="btn primary">{t('Change password')}</button></div>
            </form>
            <div class="card">
              <h2>{t('A good password')}</h2>
              <ul class="muted tips">
                <li>{t('At least 10 characters; a short sentence is easy to remember and hard to guess.')}</li>
                <li>{t('Not used on any other site.')}</li>
                <li>{t('Turn on two-factor sign-in too: a stolen password is then not enough.')}</li>
              </ul>
              <p class="muted small">{t('Your email and language are on')} <a href="/account">{t('My account')}</a>.</p>
            </div>
          </div>
        </Match>

        <Match when={tab() === '2fa'}>
          <div class="card maxw-form">
            <Switch fallback={<>
              <h2>{t('Two-factor sign-in is off')}</h2>
              <p class="muted">{t('Add a second step at sign-in with a code from your phone.')}</p>
              <button class="btn primary" onClick={startTotp}><Icon name="shield" />{t('Set up 2FA')}</button>
            </>}>
              <Match when={session.user?.totp_enabled}>
                <div class="note ok mb-4">{t('Two-factor sign-in is on. You need a code from your authenticator app to sign in.')}</div>
                <form class="form" onSubmit={disableTotp}>
                  <Pw label="Password" key="offPw" auto="current-password" hint="Enter your password to turn 2FA off." />
                  <div><button class="btn danger">{t('Turn off 2FA')}</button></div>
                </form>
              </Match>
              <Match when={s.setup}>
                <h2>{t('Scan this code')}</h2>
                <p class="muted">{t('Use an authenticator app (Aegis, Google Authenticator, 1Password, Bitwarden), then enter the 6-digit code it shows.')}</p>
                <div class="row" style={{ 'align-items': 'flex-start', gap: '20px' }}>
                  {/* The QR code is an SVG the panel itself draws. */}
                  <div class="qr" innerHTML={s.setup.svg} />
                  <div class="grow stack">
                    <div><div class="small muted">{t('Or enter this key by hand')}</div><div class="secret">{s.setup.secret}</div></div>
                    <form class="row" onSubmit={enableTotp}>
                      <input value={s.code} onInput={(e) => (s.code = e.currentTarget.value)} inputmode="numeric" maxlength="7" placeholder="123456" style={{ width: '140px' }} required />
                      <button class="btn primary"><Icon name="check" />{t('Turn on')}</button>
                    </form>
                  </div>
                </div>
              </Match>
            </Switch>
          </div>
        </Match>

        <Match when={tab() === 'sessions'}>
          <div class="card flush">
            <table>
              <thead><tr><th>{t('Device')}</th><th>{t('IP')}</th><th>{t('Signed in')}</th><th>{t('Last seen')}</th><th /></tr></thead>
              <tbody>
                <For each={s.sessions}>
                  {(x) => (
                    <tr>
                      <td class="small" style={{ 'max-width': '360px' }}>{x.user_agent || t('Unknown')} <Show when={x.current}><span class="badge ok">{t('This device')}</span></Show></td>
                      <td class="mono">{x.ip}</td>
                      <td class="muted small">{date(x.created_at)}</td>
                      <td class="muted small">{ago(x.last_seen)}</td>
                      <td class="actions"><Show when={!x.current}><button class="btn sm" onClick={() => revoke(x)}>{t('Sign out')}</button></Show></td>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
          </div>
        </Match>

        <Match when={tab() === 'tokens'}>
          <div class="stack">
            <form class="card row" onSubmit={createToken}>
              <input value={s.tokName} onInput={(e) => (s.tokName = e.currentTarget.value)} placeholder={t('Token name, e.g. billing')} required maxlength="60" style={{ 'max-width': '280px' }} />
              <select onChange={(e) => (s.tokScope = e.currentTarget.value)} style={{ width: '160px' }}><option value="read" selected={s.tokScope === 'read'}>{t('Read only')}</option><option value="write" selected={s.tokScope === 'write'}>{t('Read and write')}</option></select>
              <button class="btn primary"><Icon name="key" />{t('Create token')}</button>
              <span class="muted small grow">{t('Send it as')} <code>{t('Authorization: Bearer <token>')}</code>.</span>
            </form>
            <div class="card flush">
              <table>
                <thead><tr><th>{t('Name')}</th><th>{t('Access')}</th><th>{t('Created')}</th><th>{t('Last used')}</th><th /></tr></thead>
                <tbody>
                  <For each={s.tokens}>
                    {(tk) => (
                      <tr>
                        <td><b>{tk.name}</b></td>
                        <td><span class={`badge ${tk.scope === 'write' ? 'warn' : ''}`}>{t(tk.scope)}</span></td>
                        <td class="muted small">{date(tk.created_at)}</td>
                        <td class="muted small">{tk.last_used ? ago(tk.last_used) : t('Never')}</td>
                        <td class="actions"><button class="btn sm icon ghost danger" onClick={() => deleteToken(tk)}><Icon name="trash" size={16} /></button></td>
                      </tr>
                    )}
                  </For>
                </tbody>
              </table>
              <Show when={!s.tokens.length}><div class="empty">{t('No API tokens.')}</div></Show>
            </div>
          </div>
        </Match>
      </Switch>

      <Show when={s.newToken}>
        <Modal title={t('Your new token')} onClose={() => (s.newToken = '')} foot={<button class="btn primary" onClick={() => (s.newToken = '')}>{t('Done')}</button>}>
          <p class="mt-0">{t('Copy it now. It is shown only once.')}</p>
          <div class="secret">{s.newToken}</div>
        </Modal>
      </Show>
    </>
  )
}
