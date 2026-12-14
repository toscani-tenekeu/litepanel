import { For, Show } from 'solid-js'
import { createMutable } from 'solid-js/store'
import Icon from '../components/Icon'
import Logo from '../components/Logo'
import { get, put, del, attempt, confirmAction, loadSession, toast } from '../api'
import { isLight } from '../brand'
import { t } from '../i18n'

// The admin brands the panel for the server and decides what resellers may do;
// a reseller brands it for its own accounts and sets their name servers.
// Pictures come in pairs: one for the light theme, one for the dark (optional).
const PICTURES = [
  { kind: 'logo', label: 'Logo', theme: 'light', hint: 'Light theme' },
  { kind: 'logo_dark', label: 'Logo', theme: 'dark', hint: 'Dark theme (optional)' },
  { kind: 'favicon', label: 'Browser tab icon', theme: 'light', hint: 'Light theme' },
  { kind: 'favicon_dark', label: 'Browser tab icon', theme: 'dark', hint: 'Dark theme (optional)' },
] as const
const ACCEPT = 'image/png,image/jpeg,image/webp,image/x-icon,image/vnd.microsoft.icon,image/svg+xml,.ico,.svg'

export default function Branding() {
  const f = createMutable<any>({ name: '', color: '', help_url: '', logo: '', logo_dark: '', favicon: '', favicon_dark: '', ns1: '', ns2: '', reseller: false, apply_all: true, allow_resellers: true, allowed: true })
  const s = createMutable({ busy: false, uploading: '' })
  const inputs: Record<string, HTMLInputElement> = {}

  const load = async () => Object.assign(f, await get('/brand'))
  load()

  async function save(e: Event) {
    e.preventDefault()
    if (f.reseller && f.ns1 && !(await confirmAction('Name servers', t("New domains of your accounts will use {0}. These names must point to this server's IP at your domain registrar (glue records), or those domains will not resolve. Existing domains keep their name servers.", [f.ns2 ? t('{0} and {1}', [f.ns1, f.ns2]) : f.ns1]), 'Save'))) return
    s.busy = true
    const body: any = { name: f.name, color: f.color, help_url: f.help_url, ns1: f.ns1, ns2: f.ns2 }
    if (!f.reseller) Object.assign(body, { apply_all: f.apply_all, allow_resellers: f.allow_resellers })
    if (await attempt(() => put('/brand', body), 'Saved')) await loadSession()
    s.busy = false
  }

  async function upload(kind: string, input: HTMLInputElement) {
    const file = input.files?.[0]
    input.value = ''
    if (!file) return
    if (file.size > 256 * 1024) return toast('The picture must be 256 KB or less', 'error')
    s.uploading = kind
    try {
      const res = await fetch(`/api/brand/logo?kind=${kind}`, { method: 'PUT', headers: { 'X-LP': '1', 'Content-Type': file.type || 'application/octet-stream' }, body: file })
      const r = await res.json().catch(() => ({}))
      if (!res.ok) return toast(r.error || 'Upload failed', 'error')
      toast('Picture saved')
      await load()
      await loadSession()
    } finally {
      s.uploading = ''
    }
  }

  async function remove(kind: string) {
    if (!(await confirmAction('Remove picture', 'Use the default one again?', 'Remove'))) return
    if (await attempt(() => del(`/brand/logo?kind=${kind}`), 'Picture removed')) {
      await load()
      await loadSession()
    }
  }

  // The live preview: what each theme will show.
  // Without an own colour, buttons are ink on paper: dark in the light theme, light in the dark one.
  const accent = (dark: boolean) => f.color || (dark ? '#ededee' : '#161618')
  const onAccent = (dark: boolean) => (isLight(accent(dark)) ? '#161618' : '#ffffff')
  const logoFor = (dark: boolean) => (dark && f.logo_dark) || f.logo
  const iconFor = (dark: boolean) => (dark && f.favicon_dark) || f.favicon
  const name = () => f.name || 'litePanel'
  const text = (key: string, label: string, placeholder: string, max?: number) => (
    <label class="field"><span>{t(label)}</span><input value={f[key]} onInput={(e) => (f[key] = e.currentTarget.value)} maxlength={max} placeholder={placeholder} /></label>
  )
  const check = (key: string, title: string, note: string) => (
    <label class="check"><input type="checkbox" checked={f[key]} onChange={(e) => (f[key] = e.currentTarget.checked)} /><span><b>{t(title)}</b><small>{t(note)}</small></span></label>
  )

  return (
    <>
      <div class="page-head">
        <div>
          <h1>{t('Branding')}</h1>
          <p>{f.reseller ? t('How the panel looks to your accounts. They cannot change it.') : t('How the panel looks on this server, and what resellers may change.')}</p>
        </div>
        <button class="btn primary" form="brand-form" disabled={s.busy}><Show when={s.busy}><span class="spin" /></Show>{t('Save')}</button>
      </div>

      <Show when={f.reseller && !f.allowed}><div class="note warn">{t("The server admin does not let resellers use their own branding. Your accounts see the server's branding; what you set here is kept for later.")}</div></Show>

      <div class="bd">
        <form id="brand-form" class="bd-main" onSubmit={save}>
          <section class="card form">
            <h2>{t('Name and help')}</h2>
            <label class="field">
              <span>{t('Panel name')}</span>
              <input value={f.name} onInput={(e) => (f.name = e.currentTarget.value)} maxlength="40" placeholder="litePanel" />
              <small>{t('Shown in the menu, the sign-in page and the browser tab. Leave empty for litePanel.')}</small>
            </label>
            <label class="field">
              <span>{t('Help link')}</span>
              <input value={f.help_url} onInput={(e) => (f.help_url = e.currentTarget.value)} placeholder="https://help.example.com or mailto:support@example.com" />
              <small>{t('Shown as "Help" in the account menu. Leave empty to hide it.')}</small>
            </label>
          </section>

          <section class="card form">
            <h2>{t('Colour')}</h2>
            <div class="row">
              <label class="check"><input type="checkbox" checked={!!f.color} onChange={(e) => (f.color = e.currentTarget.checked ? f.color || '#ff4438' : '')} />{t('Own colour')}</label>
              <Show when={f.color}>
                <input value={f.color} onInput={(e) => (f.color = e.currentTarget.value)} type="color" class="bd-color" />
                <code class="small">{f.color}</code>
              </Show>
            </div>
            <small class="muted">{t('Buttons, links and the current page in the menu. Text switches to dark on light colours.')}</small>
          </section>

          <section class="card">
            <h2>{t('Logos and icons')}</h2>
            <p class="muted small m0 mb-4">{t('PNG, JPEG, WebP, ICO or SVG, up to 256 KB. Without a dark version, the light one is used in both themes.')} {t('A logo replaces the panel name in the menu, so include the name in it.')}</p>
            <div class="bd-pics">
              <For each={PICTURES}>
                {(p) => (
                  <div class="bd-pic">
                    <div class={`bd-pic-view ${p.theme}`}>
                      <Show when={s.uploading !== p.kind} fallback={<span class="spin" />}>
                        <Show when={f[p.kind]} fallback={<span class="muted small">{t('None')}</span>}>
                          <img src={f[p.kind]} alt="" class={p.kind.startsWith('favicon') ? 'bd-fav' : 'bd-logo'} />
                        </Show>
                      </Show>
                    </div>
                    <div class="bd-pic-info">
                      <b>{t(p.label)}</b>
                      <span class="muted small">{t(p.hint)}</span>
                    </div>
                    <div class="row gap-1 nowrap">
                      <button type="button" class="btn sm" onClick={() => inputs[p.kind]?.click()}><Icon name="upload" size={14} />{t(f[p.kind] ? 'Replace' : 'Upload')}</button>
                      <Show when={f[p.kind]}><button type="button" class="btn sm icon ghost danger" title={t('Remove')} onClick={() => remove(p.kind)}><Icon name="trash" size={14} /></button></Show>
                    </div>
                    <input ref={(el) => (inputs[p.kind] = el)} type="file" accept={ACCEPT} hidden onChange={(e) => upload(p.kind, e.currentTarget)} />
                  </div>
                )}
              </For>
            </div>
          </section>

          <Show
            when={!f.reseller}
            fallback={
              <section class="card form">
                <h2>{t('Name servers')}</h2>
                <div class="grid g2">
                  {text('ns1', 'First name server', 'ns1.example.com')}
                  {text('ns2', 'Second name server', 'ns2.example.com')}
                </div>
                <small class="muted">{t("Used for new domains of your accounts. Leave empty to use the server's.")}</small>
              </section>
            }
          >
            <section class="card form">
              <h2>{t('Resellers')}</h2>
              {check('apply_all', 'Apply my branding to resellers and their accounts', 'When off, they see litePanel unless they set their own. Your own accounts always see your branding.')}
              {check('allow_resellers', 'Let resellers use their own branding', 'What a reseller sets then replaces yours for its accounts.')}
            </section>
          </Show>
        </form>

        <aside class="bd-preview">
          <div class="bd-preview-title">{t('Preview')}</div>
          <For each={[false, true]}>
            {(dark) => (
              <div class="bd-mock" classList={{ dark }}>
                <div class="bd-tab">
                  <Show when={iconFor(dark)} fallback={<Logo size={12} />}><img src={iconFor(dark)} alt="" /></Show>
                  <span>{name()}</span>
                </div>
                <div class="bd-app">
                  <div class="bd-side">
                    <div class="bd-brand"><Show when={logoFor(dark)} fallback={<><Logo size={16} /><span>{name()}</span></>}><img src={logoFor(dark)} alt="" /></Show></div>
                    <div class="bd-item on" style={{ color: accent(dark), background: `color-mix(in srgb, ${accent(dark)} 12%, transparent)` }}>{t('Dashboard')}</div>
                    <div class="bd-item">{t('Domains')}</div>
                    <div class="bd-item">{t('Files')}</div>
                  </div>
                  <div class="bd-stage">
                    <div class="bd-line" style={{ width: '55%' }} />
                    <div class="bd-line" style={{ width: '80%', opacity: 0.6 }} />
                    <span class="bd-btn" style={{ background: accent(dark), color: onAccent(dark) }}>{t('Save')}</span>
                  </div>
                </div>
                <div class="bd-mock-label">{dark ? t('Dark theme') : t('Light theme')}</div>
              </div>
            )}
          </For>
        </aside>
      </div>
    </>
  )
}
