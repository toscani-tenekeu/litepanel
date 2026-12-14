import { createEffect, createSignal, For, on, Show } from 'solid-js'
import { session, get, post, attempt } from '../api'
import Modal from './Modal'
import Icon from './Icon'
import { t } from '../i18n'
import { creating, setCreating, managerRole, goUser, goManager } from '../level'

export default function LevelSwitch() {
  const [packages, setPackages] = createSignal<any[]>([])
  const [username, setUsername] = createSignal('')
  const [packageId, setPackageId] = createSignal<number | null>(null)
  const [busy, setBusy] = createSignal(false)

  createEffect(on(creating, async (open) => {
    if (!open) return
    setUsername(session.switched ? '' : session.user?.username || '')
    try {
      const all = await get('/packages')
      const list = (Array.isArray(all) ? all : []).filter((p: any) => p.kind === 'user')
      setPackages(list)
      setPackageId(list[0]?.id ?? null)
    } catch {}
  }))

  async function create(e: Event) {
    e.preventDefault()
    setBusy(true)
    const ok = await attempt(async () => {
      await post('/auth/personal', { username: username().trim(), package_id: packageId() })
      await post('/auth/switch')
    })
    setBusy(false)
    if (!ok) return
    setCreating(false)
    window.location.assign('/')
  }
  const mgr = () => t(managerRole() === 'reseller' ? 'Reseller' : 'Admin')

  return (
    <>
      <div class="level-switch" role="group" aria-label={t('Level')}>
        <button classList={{ on: !session.switched }} aria-pressed={!session.switched} aria-label={mgr()} title={mgr()} onClick={goManager}>
          <Icon class="ls-icon" name="shield" size={16} /><span class="ls-word">{mgr()}</span>
        </button>
        <button classList={{ on: !!session.switched }} aria-pressed={!!session.switched} aria-label={t('User')} title={t('User')} onClick={goUser}>
          <Icon class="ls-icon" name="user" size={16} /><span class="ls-word">{t('User')}</span>
        </button>
      </div>
      <Show when={creating()}>
        <Modal
          title="Create your personal account"
          onClose={() => setCreating(false)}
          foot={<>
            <button class="btn" type="button" onClick={() => setCreating(false)}>{t('Cancel')}</button>
            <button class="btn primary" type="submit" form="personal-form" disabled={busy() || !packageId()}>{t('Create')}</button>
          </>}
        >
          <form id="personal-form" onSubmit={create}>
            <p class="m0">{t('It holds your own websites, email and files.')}</p>
            <label class="field"><span>{t('Username')}</span><input value={username()} onInput={(e) => setUsername(e.currentTarget.value)} required pattern="[a-z][a-z0-9]{2,15}" autocomplete="off" /></label>
            <label class="field"><span>{t('Package')}</span>
              <select required value={packageId() ?? ''} onChange={(e) => setPackageId(Number(e.currentTarget.value))}>
                <For each={packages()}>{(p) => <option value={p.id}>{p.name}</option>}</For>
              </select>
            </label>
          </form>
        </Modal>
      </Show>
    </>
  )
}
