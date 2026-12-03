<script setup lang="ts">
import { t } from '../i18n'
import { onMounted, ref } from 'vue'
import { get, put, post, del, attempt, confirmAction, date } from '../api'

const s = ref<any>(null)
const hostname = ref('')
const port = ref(0)
const domain = ref('')
const email = ref('')
const task = ref<any>(null)
// What resellers may do on this server.
const policies = ref<any[]>([])

async function load() {
  s.value = await get('/settings')
  policies.value = await get('/policies').catch(() => [])
  hostname.value = s.value.hostname
  port.value = s.value.port
  domain.value = s.value.tls.domain || ''
  email.value = s.value.tls.email || ''
}
onMounted(load)

async function savePolicies() {
  const body = Object.fromEntries(policies.value.map((p) => [p.key, p.on]))
  await attempt(() => put('/policies', body), 'Saved')
}

async function saveHost() {
  if (!(await confirmAction('Change hostname', t("Rename this server to {0}? Mail, the DNS addon's name server and webmail follow the new name; it must point to this server, or mail from here may be refused.", [hostname.value]), 'Rename'))) return
  attempt(() => put('/settings', { hostname: hostname.value }), 'Hostname changed')
}

async function savePort() {
  if (!(await confirmAction('Change panel port', t('The panel restarts on port {0}. Make sure this port is reachable before you continue.', [port.value]), 'Change port'))) return
  if (await attempt(() => post('/settings/port', { port: port.value }))) {
    const url = `${location.protocol}//${location.hostname}:${port.value}/`
    setTimeout(() => (location.href = url), 2500)
  }
}

async function follow(id: number) {
  task.value = await get(`/tasks/${id}`)
  if (task.value.status === 'running') setTimeout(() => follow(id), 2000)
  else if (task.value.status === 'done') setTimeout(() => (location.href = `https://${domain.value}:${s.value.port}/`), 3000)
}

async function enableTls() {
  if (!(await confirmAction('Turn on HTTPS', t("Get a Let's Encrypt certificate for {0}? It must point to this server and port 80 must be open. The panel then restarts on HTTPS.", [domain.value]), 'Turn on'))) return
  let r: any
  if (await attempt(async () => (r = await post('/settings/tls', { domain: domain.value, email: email.value })))) follow(r.task)
}

async function disableTls() {
  if (!(await confirmAction('Turn off HTTPS', 'The panel restarts on plain HTTP.', 'Turn off'))) return
  if (await attempt(() => del('/settings/tls'))) setTimeout(() => (location.href = `http://${location.hostname}:${s.value.port}/`), 2500)
}
</script>

<template>
  <div class="page-head"><div><h1>{{ $t('Settings') }}</h1><p>{{ $t('litePanel {0}', [s?.version]) }}</p></div></div>
  <div v-if="s" class="grid g2">
    <form class="card form" @submit.prevent="saveHost">
      <h2>{{ $t('Server hostname') }}</h2>
      <label class="field"><span>{{ $t('Hostname') }}</span><input v-model="hostname" required /><small>{{ $t('For example server1.example.com.') }}</small></label>
      <div><button class="btn primary">{{ $t('Save') }}</button></div>
    </form>

    <form class="card form" @submit.prevent="savePort">
      <h2>{{ $t('Panel port') }}</h2>
      <label class="field"><span>{{ $t('Port') }}</span><input v-model.number="port" type="number" min="1024" max="65535" required />
        <small>{{ $t('The firewall and ufw/firewalld are updated for you.') }}</small></label>
      <div><button class="btn primary" :disabled="port === s.port">{{ $t('Change port') }}</button></div>
    </form>

    <form class="card form" @submit.prevent="enableTls" style="grid-column: 1 / -1">
      <div class="spread">
        <h2 class="m0">{{ $t('HTTPS for the panel') }}</h2>
        <span class="badge" :class="s.tls.active ? 'ok' : ''">{{ s.tls.active ? $t('On') : $t('Off') }}</span>
      </div>
      <p class="muted m0">{{ $t('A free Let\'s Encrypt certificate. The domain must point to this server and port 80 must be free and reachable while it is issued. It renews by itself.') }}</p>
      <div class="form cols">
        <label class="field"><span>{{ $t('Domain') }}</span><input v-model="domain" :placeholder="$t('panel.example.com')" required /></label>
        <label class="field"><span>{{ $t('Email (optional)') }}</span><input v-model="email" type="email" :placeholder="$t('For expiry notices')" /></label>
      </div>
      <div v-if="s.tls.issued_at" class="muted small">{{ $t('Certificate for {0} issued {1}.', [s.tls.domain, date(s.tls.issued_at)]) }}</div>
      <div v-if="task?.status === 'running'" class="note row"><span class="spin" />{{ $t('Getting the certificate...') }}</div>
      <div v-else-if="task?.status === 'failed'" class="note bad">{{ task.log }}</div>
      <div v-else-if="task?.status === 'done'" class="note ok">{{ task.log }}</div>
      <div class="row">
        <button class="btn primary" :disabled="task?.status === 'running'">{{ s.tls.enabled ? $t('Get a new certificate') : $t('Turn on HTTPS') }}</button>
        <button v-if="s.tls.enabled" type="button" class="btn" @click="disableTls">{{ $t('Turn off HTTPS') }}</button>
      </div>
    </form>

    <form class="card form" @submit.prevent="savePolicies">
      <h2>{{ $t('Resellers') }}</h2>
      <p class="muted m0">{{ $t('What resellers may do. Their accounts never get more than the reseller has. Branding is set on the Branding page.') }}</p>
      <label v-for="p in policies" :key="p.key" class="check"><input v-model="p.on" type="checkbox" />{{ $t(p.label) }}</label>
      <div><button class="btn primary">{{ $t('Save') }}</button></div>
    </form>
  </div>
</template>
