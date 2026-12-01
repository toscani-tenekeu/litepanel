<script setup lang="ts">
import { onMounted, ref } from 'vue'
import Icon from '../components/Icon.vue'
import { get, put, attempt, confirmAction, loadSession } from '../api'

// The admin names the panel for the whole server; a reseller names it for its own
// accounts and can give their new domains its own name servers.
const f = ref({ name: '', ns1: '', ns2: '', reseller: false })
const busy = ref(false)

onMounted(async () => {
  f.value = await get('/brand')
})

async function save() {
  const ns = f.value.reseller && f.value.ns1
  if (ns && !(await confirmAction('Name servers', `New domains of your accounts will use ${f.value.ns1}${f.value.ns2 ? ` and ${f.value.ns2}` : ''}. These names must point to this server's IP at your domain registrar (glue records), or those domains will not resolve. Existing domains keep their name servers.`, 'Save'))) return
  busy.value = true
  if (await attempt(() => put('/brand', { name: f.value.name, ns1: f.value.ns1, ns2: f.value.ns2 }), 'Saved')) await loadSession()
  busy.value = false
}
</script>

<template>
  <div class="page-head">
    <div>
      <h1>{{ $t('Branding') }}</h1>
      <p>{{ f.reseller ? $t('How the panel looks to your accounts.') : $t('How the panel looks to everyone on this server. Resellers can set their own.') }}</p>
    </div>
  </div>

  <form class="grid g2" @submit.prevent="save">
    <div class="card">
      <h2><Icon name="sliders" /> {{ $t('Panel name') }}</h2>
      <label class="field">
        <span>{{ $t('Name') }}</span>
        <input v-model="f.name" maxlength="40" placeholder="litePanel" />
        <small>{{ $t('Shown in the sidebar and the browser tab. Leave empty for litePanel.') }}</small>
      </label>
    </div>

    <div v-if="f.reseller" class="card">
      <h2><Icon name="dns" /> {{ $t('Name servers') }}</h2>
      <label class="field"><span>{{ $t('First name server') }}</span><input v-model="f.ns1" placeholder="ns1.example.com" /></label>
      <label class="field"><span>{{ $t('Second name server') }}</span><input v-model="f.ns2" placeholder="ns2.example.com" /></label>
      <small class="muted">{{ $t('Used for new domains of your accounts. Leave empty to use the server\'s.') }}</small>
    </div>

    <div class="row" style="grid-column: 1 / -1">
      <button class="btn primary" :disabled="busy"><span v-if="busy" class="spin" />{{ $t('Save') }}</button>
    </div>
  </form>
</template>
