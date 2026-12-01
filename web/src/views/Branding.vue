<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import Icon from '../components/Icon.vue'
import Logo from '../components/Logo.vue'
import { get, put, del, attempt, confirmAction, loadSession, toast } from '../api'
import { isLight } from '../brand'
import { t } from '../i18n'

// The admin brands the panel for the server and decides what resellers may do;
// a reseller brands it for its own accounts and sets their name servers.
// Pictures come in pairs: one for the light theme, one for the dark (optional).
const f = ref<any>({ name: '', color: '', help_url: '', logo: '', logo_dark: '', favicon: '', favicon_dark: '', ns1: '', ns2: '', reseller: false, apply_all: true, allow_resellers: true, allowed: true })
const busy = ref(false)
const useColor = computed({
  get: () => !!f.value.color,
  set: (v: boolean) => (f.value.color = v ? f.value.color || '#0f62fe' : ''),
})

const pictures = [
  { kind: 'logo', label: 'Logo', theme: 'light', hint: 'Light theme' },
  { kind: 'logo_dark', label: 'Logo', theme: 'dark', hint: 'Dark theme (optional)' },
  { kind: 'favicon', label: 'Browser tab icon', theme: 'light', hint: 'Light theme' },
  { kind: 'favicon_dark', label: 'Browser tab icon', theme: 'dark', hint: 'Dark theme (optional)' },
] as const
const uploading = ref('')
const inputs = ref<Record<string, HTMLInputElement | null>>({})

async function load() {
  f.value = { ...f.value, ...(await get('/brand')) }
}
onMounted(load)

async function save() {
  const v = f.value
  if (v.reseller && v.ns1 && !(await confirmAction('Name servers', `New domains of your accounts will use ${v.ns1}${v.ns2 ? ` and ${v.ns2}` : ''}. These names must point to this server's IP at your domain registrar (glue records), or those domains will not resolve. Existing domains keep their name servers.`, 'Save'))) return
  busy.value = true
  const body: any = { name: v.name, color: v.color, help_url: v.help_url, ns1: v.ns1, ns2: v.ns2 }
  if (!v.reseller) Object.assign(body, { apply_all: v.apply_all, allow_resellers: v.allow_resellers })
  if (await attempt(() => put('/brand', body), 'Saved')) await loadSession()
  busy.value = false
}

async function upload(kind: string, e: Event) {
  const input = e.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file) return
  if (file.size > 256 * 1024) return toast('The picture must be 256 KB or less', 'error')
  uploading.value = kind
  try {
    const res = await fetch(`/api/brand/logo?kind=${kind}`, { method: 'PUT', headers: { 'X-LP': '1', 'Content-Type': file.type || 'application/octet-stream' }, body: file })
    const r = await res.json().catch(() => ({}))
    if (!res.ok) return toast(r.error || 'Upload failed', 'error')
    toast('Picture saved')
    await load()
    await loadSession()
  } finally {
    uploading.value = ''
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
const accent = computed(() => f.value.color || '#0f62fe')
const onAccent = computed(() => (isLight(accent.value) ? '#161616' : '#ffffff'))
const logoFor = (dark: boolean) => (dark && f.value.logo_dark) || f.value.logo
const iconFor = (dark: boolean) => (dark && f.value.favicon_dark) || f.value.favicon
</script>

<template>
  <div class="page-head">
    <div>
      <h1>{{ $t('Branding') }}</h1>
      <p>{{ f.reseller ? $t('How the panel looks to your accounts. They cannot change it.') : $t('How the panel looks on this server, and what resellers may change.') }}</p>
    </div>
    <button class="btn primary" form="brand-form" :disabled="busy"><span v-if="busy" class="spin" />{{ $t('Save') }}</button>
  </div>

  <div v-if="f.reseller && !f.allowed" class="note warn">{{ $t('The server admin does not let resellers use their own branding. Your accounts see the server\'s branding; what you set here is kept for later.') }}</div>

  <div class="bd">
    <form id="brand-form" class="bd-main" @submit.prevent="save">
      <section class="card form">
        <h2>{{ $t('Name and help') }}</h2>
        <label class="field">
          <span>{{ $t('Panel name') }}</span>
          <input v-model="f.name" maxlength="40" placeholder="litePanel" />
          <small>{{ $t('Shown in the menu, the sign-in page and the browser tab. Leave empty for litePanel.') }}</small>
        </label>
        <label class="field">
          <span>{{ $t('Help link') }}</span>
          <input v-model="f.help_url" placeholder="https://help.example.com or mailto:support@example.com" />
          <small>{{ $t('Shown as "Help" in the account menu. Leave empty to hide it.') }}</small>
        </label>
      </section>

      <section class="card form">
        <h2>{{ $t('Colour') }}</h2>
        <div class="row">
          <label class="check"><input v-model="useColor" type="checkbox" />{{ $t('Own colour') }}</label>
          <template v-if="useColor">
            <input v-model="f.color" type="color" class="bd-color" />
            <code class="small">{{ f.color }}</code>
          </template>
        </div>
        <small class="muted">{{ $t('Buttons, links and the current page in the menu. Text switches to dark on light colours.') }}</small>
      </section>

      <section class="card">
        <h2>{{ $t('Logos and icons') }}</h2>
        <p class="muted small" style="margin: 0 0 1rem">{{ $t('PNG, JPEG, WebP, ICO or SVG, up to 256 KB. Without a dark version, the light one is used in both themes.') }} {{ $t('A logo replaces the panel name in the menu, so include the name in it.') }}</p>
        <div class="bd-pics">
          <div v-for="p in pictures" :key="p.kind" class="bd-pic">
            <div class="bd-pic-view" :class="p.theme">
              <span v-if="uploading === p.kind" class="spin" />
              <img v-else-if="f[p.kind]" :src="f[p.kind]" alt="" :class="p.kind.startsWith('favicon') ? 'bd-fav' : 'bd-logo'" />
              <span v-else class="muted small">{{ $t('None') }}</span>
            </div>
            <div class="bd-pic-info">
              <b>{{ $t(p.label) }}</b>
              <span class="muted small">{{ $t(p.hint) }}</span>
            </div>
            <div class="row" style="gap: 4px; flex-wrap: nowrap">
              <button type="button" class="btn sm" @click="inputs[p.kind]?.click()"><Icon name="upload" :size="14" />{{ $t(f[p.kind] ? 'Replace' : 'Upload') }}</button>
              <button v-if="f[p.kind]" type="button" class="btn sm icon ghost danger" :title="$t('Remove')" @click="remove(p.kind)"><Icon name="trash" :size="14" /></button>
            </div>
            <input :ref="(el) => (inputs[p.kind] = el as HTMLInputElement)" type="file" accept="image/png,image/jpeg,image/webp,image/x-icon,image/vnd.microsoft.icon,image/svg+xml,.ico,.svg" hidden @change="upload(p.kind, $event)" />
          </div>
        </div>
      </section>

      <section v-if="!f.reseller" class="card form">
        <h2>{{ $t('Resellers') }}</h2>
        <label class="check"><input v-model="f.apply_all" type="checkbox" /><span><b>{{ $t('Apply my branding to resellers and their accounts') }}</b><small>{{ $t('When off, they see litePanel unless they set their own. Your own accounts always see your branding.') }}</small></span></label>
        <label class="check"><input v-model="f.allow_resellers" type="checkbox" /><span><b>{{ $t('Let resellers use their own branding') }}</b><small>{{ $t('What a reseller sets then replaces yours for its accounts.') }}</small></span></label>
      </section>
      <section v-else class="card form">
        <h2>{{ $t('Name servers') }}</h2>
        <div class="grid g2">
          <label class="field"><span>{{ $t('First name server') }}</span><input v-model="f.ns1" placeholder="ns1.example.com" /></label>
          <label class="field"><span>{{ $t('Second name server') }}</span><input v-model="f.ns2" placeholder="ns2.example.com" /></label>
        </div>
        <small class="muted">{{ $t('Used for new domains of your accounts. Leave empty to use the server\'s.') }}</small>
      </section>
    </form>

    <aside class="bd-preview">
      <div class="bd-preview-title">{{ $t('Preview') }}</div>
      <div v-for="dark in [false, true]" :key="String(dark)" class="bd-mock" :class="{ dark }">
        <div class="bd-tab">
          <img v-if="iconFor(dark)" :src="iconFor(dark)" alt="" /><Logo v-else :size="12" />
          <span>{{ f.name || 'litePanel' }}</span>
        </div>
        <div class="bd-app">
          <div class="bd-side">
            <div class="bd-brand"><img v-if="logoFor(dark)" :src="logoFor(dark)" alt="" /><template v-else><Logo :size="16" /><span>{{ f.name || 'litePanel' }}</span></template></div>
            <div class="bd-item on" :style="{ color: accent, background: `color-mix(in srgb, ${accent} 12%, transparent)` }">{{ $t('Dashboard') }}</div>
            <div class="bd-item">{{ $t('Domains') }}</div>
            <div class="bd-item">{{ $t('Files') }}</div>
          </div>
          <div class="bd-stage">
            <div class="bd-line" style="width: 55%" />
            <div class="bd-line" style="width: 80%; opacity: 0.6" />
            <span class="bd-btn" :style="{ background: accent, color: onAccent }">{{ $t('Save') }}</span>
          </div>
        </div>
        <div class="bd-mock-label">{{ dark ? $t('Dark theme') : $t('Light theme') }}</div>
      </div>
    </aside>
  </div>
</template>
