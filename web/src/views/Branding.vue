<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import Icon from '../components/Icon.vue'
import Logo from '../components/Logo.vue'
import { get, put, del, attempt, confirmAction, loadSession, toast } from '../api'
import { isLight } from '../brand'

// The admin brands the panel for the server and decides what resellers may do;
// a reseller brands it for its own accounts and sets their name servers.
const f = ref<any>({ name: '', color: '', help_url: '', logo: '', ns1: '', ns2: '', reseller: false, apply_all: true, allow_resellers: true, allowed: true })
const busy = ref(false)
const fileInput = ref<HTMLInputElement>()
const useColor = computed({
  get: () => !!f.value.color,
  set: (v: boolean) => (f.value.color = v ? f.value.color || '#0f62fe' : ''),
})

async function load() {
  f.value = await get('/brand')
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

async function upload(e: Event) {
  const file = (e.target as HTMLInputElement).files?.[0]
  if (!file) return
  if (file.size > 256 * 1024) return toast('The logo must be 256 KB or less', 'error')
  const res = await fetch('/api/brand/logo', { method: 'PUT', headers: { 'X-LP': '1', 'Content-Type': file.type || 'application/octet-stream' }, body: file })
  const r = await res.json().catch(() => ({}))
  if (!res.ok) return toast(r.error || 'Upload failed', 'error')
  toast('Logo saved')
  await load()
  await loadSession()
}

async function removeLogo() {
  if (!(await confirmAction('Remove logo', 'Use the default logo again?', 'Remove'))) return
  if (await attempt(() => del('/brand/logo'), 'Logo removed')) {
    await load()
    await loadSession()
  }
}
</script>

<template>
  <div class="page-head">
    <div>
      <h1>{{ $t('Branding') }}</h1>
      <p>{{ f.reseller ? $t('How the panel looks to your accounts. They cannot change it.') : $t('How the panel looks on this server, and what resellers may change.') }}</p>
    </div>
  </div>

  <div v-if="f.reseller && !f.allowed" class="note warn">{{ $t('The server admin does not let resellers use their own branding. Your accounts see the server\'s branding; what you set here is kept for later.') }}</div>

  <form class="grid g2" @submit.prevent="save">
    <div class="card form" style="align-content: start">
      <h2><Icon name="sliders" /> {{ $t('Identity') }}</h2>
      <div class="brand-preview" :style="f.color ? { background: f.color, color: isLight(f.color) ? '#161616' : '#fff' } : {}">
        <img v-if="f.logo" :src="f.logo" alt="" class="brand-logo" /><Logo v-else plain :size="24" />
        <span>{{ f.name || 'litePanel' }}</span>
      </div>
      <label class="field">
        <span>{{ $t('Panel name') }}</span>
        <input v-model="f.name" maxlength="40" placeholder="litePanel" />
        <small>{{ $t('Shown in the sidebar, the sign-in page and the browser tab. Leave empty for litePanel.') }}</small>
      </label>
      <div class="field">
        <span>{{ $t('Logo') }}</span>
        <div class="row">
          <button type="button" class="btn" @click="fileInput?.click()"><Icon name="upload" />{{ $t(f.logo ? 'Replace' : 'Upload') }}</button>
          <button v-if="f.logo" type="button" class="btn ghost" @click="removeLogo"><Icon name="trash" />{{ $t('Remove') }}</button>
          <input ref="fileInput" type="file" accept="image/png,image/jpeg,image/webp" hidden @change="upload" />
        </div>
        <small>{{ $t('PNG, JPEG or WebP, up to 256 KB. A wide logo on a transparent background looks best.') }}</small>
      </div>
      <div class="field">
        <span>{{ $t('Colour') }}</span>
        <div class="row">
          <label class="check"><input v-model="useColor" type="checkbox" />{{ $t('Own colour') }}</label>
          <input v-if="useColor" v-model="f.color" type="color" style="width: 3.5rem; height: 2.25rem; padding: 2px" />
          <code v-if="useColor" class="small">{{ f.color }}</code>
        </div>
        <small>{{ $t('Sidebar and buttons. Text switches to dark on light colours.') }}</small>
      </div>
      <label class="field">
        <span>{{ $t('Help link') }}</span>
        <input v-model="f.help_url" placeholder="https://help.example.com or mailto:support@example.com" />
        <small>{{ $t('Shown as "Help" in the account menu. Leave empty to hide it.') }}</small>
      </label>
    </div>

    <div class="card form" style="align-content: start">
      <template v-if="!f.reseller">
        <h2><Icon name="users" /> {{ $t('Resellers') }}</h2>
        <label class="check"><input v-model="f.apply_all" type="checkbox" />{{ $t('Apply my branding to resellers and their accounts') }}</label>
        <small class="muted check-help">{{ $t('When off, they see litePanel unless they set their own. Your own accounts always see your branding.') }}</small>
        <label class="check"><input v-model="f.allow_resellers" type="checkbox" />{{ $t('Let resellers use their own branding') }}</label>
        <small class="muted check-help">{{ $t('What a reseller sets then replaces yours for its accounts.') }}</small>
      </template>
      <template v-else>
        <h2><Icon name="dns" /> {{ $t('Name servers') }}</h2>
        <label class="field"><span>{{ $t('First name server') }}</span><input v-model="f.ns1" placeholder="ns1.example.com" /></label>
        <label class="field"><span>{{ $t('Second name server') }}</span><input v-model="f.ns2" placeholder="ns2.example.com" /></label>
        <small class="muted">{{ $t('Used for new domains of your accounts. Leave empty to use the server\'s.') }}</small>
      </template>
    </div>

    <div class="row" style="grid-column: 1 / -1">
      <button class="btn primary" :disabled="busy"><span v-if="busy" class="spin" />{{ $t('Save') }}</button>
    </div>
  </form>
</template>
