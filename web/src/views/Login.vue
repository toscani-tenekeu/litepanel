<script setup lang="ts">
import { ref, nextTick, onMounted } from 'vue'
import { brand, brandLogo, customName, applyBrand } from '../brand'
import { useRouter } from 'vue-router'
import Logo from '../components/Logo.vue'
import Icon from '../components/Icon.vue'
import { isDark, toggleTheme } from '../theme'
import { get, post, loadSession } from '../api'
// The server's branding (set by the admin) on the sign-in page.
onMounted(() => get('/brand/public').then(applyBrand).catch(() => {}))
import { languages, lang, setLanguage, type Lang } from '../i18n'

const router = useRouter()
const username = ref('')
const password = ref('')
const showPw = ref(false)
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
  <div class="signin-page">
      <form class="signin form" @submit.prevent="submit">
        <div class="brand"><img v-if="brandLogo" :src="brandLogo" :alt="brand.name || 'litePanel'" class="brand-logo" /><template v-else-if="customName"><Logo />{{ brand.name }}</template><Logo v-else variant="full" :size="32" /></div>
        <div>
          <h2>{{ $t('Sign in') }}</h2>
        </div>
        <template v-if="!needCode">
          <label class="field"><span>{{ $t('Username') }}</span><input v-model="username" autocomplete="username" autofocus required /></label>
          <label class="field"><span>{{ $t('Password') }}</span><span class="pw-wrap"><input v-model="password" :type="showPw ? 'text' : 'password'" autocomplete="current-password" required /><button type="button" class="pw-eye" :aria-label="$t(showPw ? 'Hide password' : 'Show password')" :title="$t(showPw ? 'Hide password' : 'Show password')" :aria-pressed="showPw" @click="showPw = !showPw"><Icon :name="showPw ? 'eye-off' : 'eye'" /></button></span></label>
        </template>
        <label v-else class="field">
          <span>{{ $t('2FA code') }}</span>
          <input ref="codeInput" v-model="code" inputmode="numeric" autocomplete="one-time-code" maxlength="7" required />
          <small>{{ $t('Open your authenticator app and enter the 6-digit code.') }}</small>
        </label>
        <div v-if="error" class="note bad">{{ $t(error) }}</div>
        <button class="btn primary" :disabled="busy">{{ $t('Sign in') }}<span v-if="busy" class="spin" /><Icon v-else name="chevron" /></button>
        <div class="lang-switch">
          <button v-for="(name, code) in languages" :key="code" type="button" class="btn ghost sm" :class="{ on: code === lang }" @click="code !== lang && setLanguage(code as Lang)">{{ name }}</button>
          <button type="button" class="btn ghost sm icon" @click="toggleTheme" :aria-label="$t(isDark ? 'Light mode' : 'Dark mode')"><Icon :name="isDark ? 'sun' : 'moon'" :size="16" /></button>
        </div>
      </form>
  </div>
</template>
