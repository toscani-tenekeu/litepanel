<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import Icon from '../components/Icon.vue'
import { session, post, attempt, loadSession, date } from '../api'
import { languages, lang, setLanguage, type Lang } from '../i18n'
import { isDark, toggleTheme } from '../theme'

// Who you are on this panel, how to reach you, and how the panel looks for you.
const email = ref(session.user?.email || '')
watch(() => session.user?.email, (v) => (email.value = v || ''))
const busy = ref(false)
const changed = computed(() => email.value.trim() !== (session.user?.email || ''))
const roleLabel = computed(() => ({ admin: 'Admin', reseller: 'Reseller', user: 'Hosting account' } as Record<string, string>)[session.user?.role || ''] || '')

async function saveEmail() {
  busy.value = true
  if (await attempt(() => post('/me/email', { email: email.value.trim() }), email.value.trim() ? 'Email saved' : 'Email removed')) await loadSession()
  busy.value = false
}
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('My account') }}</h1><p>{{ $t('Your details and how the panel looks for you. Password and sign-in are under Security.') }}</p></div>
    <router-link to="/security" class="btn"><Icon name="lock" />{{ $t('Security') }}</router-link>
  </div>

  <div class="grid g2" style="align-items: start">
    <div class="card">
      <h2><Icon name="user" /> {{ $t('Profile') }}</h2>
      <table class="kv"><tbody>
        <tr><td class="muted">{{ $t('Username') }}</td><td><b>{{ session.user?.username }}</b> <span class="muted small">· {{ $t('used to sign in, cannot be changed') }}</span></td></tr>
        <tr><td class="muted">{{ $t('Role') }}</td><td>{{ $t(roleLabel) }}</td></tr>
        <tr><td class="muted">{{ $t('Email') }}</td><td>{{ session.user?.email || $t('None yet') }}</td></tr>
        <tr><td class="muted">{{ $t('Member since') }}</td><td>{{ date(session.user?.created_at) }}</td></tr>
      </tbody></table>

      <form class="form" style="margin-top: 1.25rem" @submit.prevent="saveEmail">
        <label class="field">
          <span>{{ $t('Email address') }}</span>
          <input v-model="email" type="email" :placeholder="$t('you@example.com')" autocomplete="email" />
          <small>{{ $t('Where the panel sends you notices (alerts, backups, certificates). You never sign in with it.') }}</small>
        </label>
        <div class="row">
          <button class="btn primary" :disabled="busy || !changed"><span v-if="busy" class="spin" />{{ $t(session.user?.email ? 'Change email' : 'Add email') }}</button>
          <button v-if="session.user?.email && !changed" type="button" class="btn ghost" :disabled="busy" @click="email = ''; saveEmail()">{{ $t('Remove') }}</button>
        </div>
      </form>
    </div>

    <div class="card form">
      <h2><Icon name="sliders" /> {{ $t('Appearance') }}</h2>
      <label class="field">
        <span>{{ $t('Language') }}</span>
        <select :value="lang" @change="setLanguage(($event.target as HTMLSelectElement).value as Lang)">
          <option v-for="(name, code) in languages" :key="code" :value="code">{{ name }}</option>
        </select>
        <small>{{ $t('Saved in this browser. The page reloads in the new language.') }}</small>
      </label>
      <div class="field" style="display: grid; gap: 6px; justify-items: start">
        <span>{{ $t('Theme') }}</span>
        <div class="seg" role="group">
          <button type="button" :class="{ on: !isDark }" @click="isDark && toggleTheme()"><Icon name="sun" :size="15" /></button>
          <button type="button" :class="{ on: isDark }" @click="!isDark && toggleTheme()"><Icon name="moon" :size="15" /></button>
        </div>
        <small>{{ $t(isDark ? 'Dark' : 'Light') }} · {{ $t('also in the top bar') }}</small>
      </div>
    </div>
  </div>
</template>
