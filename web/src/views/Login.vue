<script setup lang="ts">
import { ref, nextTick } from 'vue'
import { useRouter } from 'vue-router'
import Logo from '../components/Logo.vue'
import { post, loadSession } from '../api'
import { languages, lang, setLanguage, type Lang } from '../i18n'

const router = useRouter()
const username = ref('')
const password = ref('')
const code = ref('')
const needCode = ref(false)
const error = ref(new URLSearchParams(location.search).get('sso') === 'expired' ? 'That sign-in link has expired or was already used. Open it again from your billing account, or sign in here.' : '')
const busy = ref(false)
const codeInput = ref<HTMLInputElement>()

async function submit() {
  error.value = ''
  busy.value = true
  try {
    const r = await post('/auth/login', { username: username.value, password: password.value, code: code.value || undefined })
    if (r.need_code) {
      needCode.value = true
      await nextTick()
      codeInput.value?.focus()
      return
    }
    await loadSession()
    router.push('/')
  } catch (e: any) {
    error.value = e.message
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="login">
    <form class="card form" @submit.prevent="submit">
      <div class="brand"><Logo />{{ $t('litePanel') }}</div>
      <template v-if="!needCode">
        <label class="field"><span>{{ $t('Username') }}</span><input v-model="username" autocomplete="username" autofocus required /></label>
        <label class="field"><span>{{ $t('Password') }}</span><input v-model="password" type="password" autocomplete="current-password" required /></label>
      </template>
      <label v-else class="field">
        <span>{{ $t('2FA code') }}</span>
        <input ref="codeInput" v-model="code" inputmode="numeric" autocomplete="one-time-code" maxlength="7" required />
        <small>{{ $t('Open your authenticator app and enter the 6-digit code.') }}</small>
      </label>
      <div v-if="error" class="note bad">{{ $t(error) }}</div>
      <button class="btn primary" :disabled="busy"><span v-if="busy" class="spin" />{{ $t('Sign in') }}</button>
      <div class="lang-switch">
        <button v-for="(name, code) in languages" :key="code" type="button" class="btn ghost sm" :class="{ on: code === lang }" @click="code !== lang && setLanguage(code as Lang)">{{ name }}</button>
      </div>
    </form>
  </div>
</template>
