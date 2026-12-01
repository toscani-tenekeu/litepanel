<script setup lang="ts">
import { onMounted, ref } from 'vue'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import { session, get, post, del, attempt, loadSession, confirmAction, date, ago } from '../api'
import { languages, lang, setLanguage, type Lang } from '../i18n'

const tab = ref('password')
const cur = ref('')
const pw = ref('')
const pw2 = ref('')
const email = ref(session.user?.email || '')
const setup = ref<any>(null)
const code = ref('')
const offPw = ref('')
const sessions = ref<any[]>([])
const tokens = ref<any[]>([])
const tokName = ref('')
const tokScope = ref('read')
const newToken = ref('')

async function loadLists() {
  ;[sessions.value, tokens.value] = await Promise.all([get('/me/sessions'), get('/me/tokens')])
}
onMounted(loadLists)

async function changePw() {
  if (!(await confirmAction('Change password', 'Change your password? You stay signed in here; every other session is signed out.', 'Change'))) return
  if (pw.value !== pw2.value) return attempt(() => Promise.reject(new Error('The new passwords do not match')))
  if (await attempt(() => post('/me/password', { current: cur.value, new: pw.value }), 'Password changed. Other sessions were signed out.')) {
    cur.value = pw.value = pw2.value = ''
    loadLists()
  }
}
const saveEmail = async () => (await attempt(() => post('/me/email', { email: email.value }), 'Email saved')) && loadSession()

const startTotp = () => attempt(async () => (setup.value = await post('/me/totp/setup')))
async function enableTotp() {
  if (await attempt(() => post('/me/totp/enable', { code: code.value }), '2FA is on')) {
    setup.value = null
    code.value = ''
    loadSession()
  }
}
async function disableTotp() {
  if (!(await confirmAction('Turn off 2FA', 'Turn off two-factor sign-in? Your account is then protected by its password only.', 'Turn off'))) return
  if (await attempt(() => post('/me/totp/disable', { password: offPw.value }), '2FA is off')) {
    offPw.value = ''
    loadSession()
  }
}

async function revoke(s: any) {
  if (!(await confirmAction('Sign out this session', `Sign out ${s.user_agent || 'this device'} (${s.ip})? It has to sign in again.`, 'Sign out'))) return
  if (await attempt(() => del(`/me/sessions/${s.id}`), 'Session signed out')) loadLists()
}

async function createToken() {
  let r: any
  if (await attempt(async () => (r = await post('/me/tokens', { name: tokName.value, scope: tokScope.value })))) {
    newToken.value = r.token
    tokName.value = ''
    loadLists()
  }
}
async function deleteToken(t: any) {
  if (!(await confirmAction('Delete token', `Delete the token ${t.name}? Anything using it stops working.`, 'Delete'))) return
  if (await attempt(() => del(`/me/tokens/${t.id}`), 'Token deleted')) loadLists()
}
</script>

<template>
  <div class="page-head"><div><h1>{{ $t('Security') }}</h1><p>{{ $t('Sign-in settings for {0}.', [session.user?.username]) }}</p></div></div>
  <div v-thumb class="tabs">
    <button v-for="[k, l] in [['password', 'Password'], ['2fa', 'Two-factor'], ['sessions', 'Sessions'], ['tokens', 'API tokens'], ['language', 'Language']]" :key="k" :class="{ on: tab === k }" @click="tab = k">{{ $t(l) }}</button>
  </div>

  <div v-if="tab === 'language'" class="card form" style="max-width: 420px">
    <label class="field"><span>{{ $t('Language') }}</span>
      <select :value="lang" @change="setLanguage(($event.target as HTMLSelectElement).value as Lang)">
        <option v-for="(name, code) in languages" :key="code" :value="code">{{ name }}</option>
      </select>
      <small>{{ $t('Saved in this browser. The page reloads in the new language.') }}</small>
    </label>
  </div>

  <div v-else-if="tab === 'password'" class="grid g2">
    <form class="card form" @submit.prevent="changePw">
      <h2>{{ $t('Change password') }}</h2>
      <label class="field"><span>{{ $t('Current password') }}</span><input v-model="cur" type="password" autocomplete="current-password" required /></label>
      <label class="field"><span>{{ $t('New password') }}</span><input v-model="pw" type="password" autocomplete="new-password" minlength="10" required /><small>{{ $t('At least 10 characters.') }}</small></label>
      <label class="field"><span>{{ $t('New password again') }}</span><input v-model="pw2" type="password" autocomplete="new-password" minlength="10" required /></label>
      <div><button class="btn primary">{{ $t('Change password') }}</button></div>
    </form>
    <form class="card form" @submit.prevent="saveEmail">
      <h2>{{ $t('Email') }}</h2>
      <label class="field"><span>{{ $t('Email address') }}</span><input v-model="email" type="email" /></label>
      <div><button class="btn primary">{{ $t('Save') }}</button></div>
    </form>
  </div>

  <div v-else-if="tab === '2fa'" class="card" style="max-width: 640px">
    <template v-if="session.user?.totp_enabled">
      <div class="note ok" style="margin-bottom: 16px">{{ $t('Two-factor sign-in is on. You need a code from your authenticator app to sign in.') }}</div>
      <form class="form" @submit.prevent="disableTotp">
        <label class="field"><span>{{ $t('Password') }}</span><input v-model="offPw" type="password" required /><small>{{ $t('Enter your password to turn 2FA off.') }}</small></label>
        <div><button class="btn danger">{{ $t('Turn off 2FA') }}</button></div>
      </form>
    </template>
    <template v-else-if="setup">
      <h2>{{ $t('Scan this code') }}</h2>
      <p class="muted">{{ $t('Use an authenticator app (Aegis, Google Authenticator, 1Password, Bitwarden), then enter the 6-digit code it shows.') }}</p>
      <div class="row" style="align-items: flex-start; gap: 20px">
        <div class="qr" v-html="setup.svg" />
        <div class="grow stack">
          <div><div class="small muted">{{ $t('Or enter this key by hand') }}</div><div class="secret">{{ setup.secret }}</div></div>
          <form class="row" @submit.prevent="enableTotp">
            <input v-model="code" inputmode="numeric" maxlength="7" placeholder="123456" style="width: 140px" required />
            <button class="btn primary"><Icon name="check" />{{ $t('Turn on') }}</button>
          </form>
        </div>
      </div>
    </template>
    <template v-else>
      <h2>{{ $t('Two-factor sign-in is off') }}</h2>
      <p class="muted">{{ $t('Add a second step at sign-in with a code from your phone.') }}</p>
      <button class="btn primary" @click="startTotp"><Icon name="shield" />{{ $t('Set up 2FA') }}</button>
    </template>
  </div>

  <div v-else-if="tab === 'sessions'" class="card flush">
    <table>
      <thead><tr><th>{{ $t('Device') }}</th><th>{{ $t('IP') }}</th><th>{{ $t('Signed in') }}</th><th>{{ $t('Last seen') }}</th><th></th></tr></thead>
      <tbody>
        <tr v-for="s in sessions" :key="s.id">
          <td class="small" style="max-width: 360px">{{ s.user_agent || $t('Unknown') }} <span v-if="s.current" class="badge ok">{{ $t('This device') }}</span></td>
          <td class="mono">{{ s.ip }}</td>
          <td class="muted small">{{ date(s.created_at) }}</td>
          <td class="muted small">{{ ago(s.last_seen) }}</td>
          <td class="actions"><button v-if="!s.current" class="btn sm" @click="revoke(s)">{{ $t('Sign out') }}</button></td>
        </tr>
      </tbody>
    </table>
  </div>

  <div v-else class="stack">
    <form class="card row" @submit.prevent="createToken">
      <input v-model="tokName" :placeholder="$t('Token name, e.g. billing')" required maxlength="60" style="max-width: 280px" />
      <select v-model="tokScope" style="width: 160px"><option value="read">{{ $t('Read only') }}</option><option value="write">{{ $t('Read and write') }}</option></select>
      <button class="btn primary"><Icon name="key" />{{ $t('Create token') }}</button>
      <span class="muted small grow">{{ $t('Send it as') }} <code>{{ $t('Authorization: Bearer &lt;token&gt;') }}</code>.</span>
    </form>
    <div class="card flush">
      <table>
        <thead><tr><th>{{ $t('Name') }}</th><th>{{ $t('Access') }}</th><th>{{ $t('Created') }}</th><th>{{ $t('Last used') }}</th><th></th></tr></thead>
        <tbody>
          <tr v-for="t in tokens" :key="t.id">
            <td><b>{{ t.name }}</b></td>
            <td><span class="badge" :class="t.scope === 'write' ? 'warn' : ''">{{ $t(t.scope) }}</span></td>
            <td class="muted small">{{ date(t.created_at) }}</td>
            <td class="muted small">{{ t.last_used ? ago(t.last_used) : $t('Never') }}</td>
            <td class="actions"><button class="btn sm icon ghost danger" @click="deleteToken(t)"><Icon name="trash" :size="16" /></button></td>
          </tr>
        </tbody>
      </table>
      <div v-if="!tokens.length" class="empty">{{ $t('No API tokens.') }}</div>
    </div>
  </div>

  <Modal v-if="newToken" :title="$t('Your new token')" @close="newToken = ''">
    <p style="margin-top: 0">{{ $t('Copy it now. It is shown only once.') }}</p>
    <div class="secret">{{ newToken }}</div>
    <template #foot><button class="btn primary" @click="newToken = ''">{{ $t('Done') }}</button></template>
  </Modal>
</template>
