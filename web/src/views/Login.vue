<script setup lang="ts">
import { ref, computed, nextTick, onMounted, onBeforeUnmount } from 'vue'
import { brand, brandLogo, applyBrand } from '../brand'
import { useRouter } from 'vue-router'
import Logo from '../components/Logo.vue'
import Icon from '../components/Icon.vue'
import { isDark, toggleTheme } from '../theme'
import { get, post, loadSession } from '../api'
// The server's branding (set by the admin) on the sign-in page.
onMounted(() => get('/brand/public').then(applyBrand).catch(() => {}))
import { languages, lang, setLanguage, type Lang } from '../i18n'

const router = useRouter()

// Showcase: three litePanel screenshots that fade into each other. Loaded after the page is ready, and only for the default look.
const slides = [
  { img: 'home', cap: 'Your server at a glance' },
  { img: 'domain', cap: 'Every website tool in one place' },
  { img: 'files', cap: 'A full file manager' },
]
const showcase = ref(false)
const cur = ref(0)
const paused = ref(false)
let timer = 0
onMounted(() => {
  const go = () => { showcase.value = true }
  'requestIdleCallback' in window ? (window as any).requestIdleCallback(go) : setTimeout(go, 200)
  if (!matchMedia('(prefers-reduced-motion: reduce)').matches)
    timer = window.setInterval(() => { if (!paused.value) cur.value = (cur.value + 1) % slides.length }, 5000)
})
onBeforeUnmount(() => clearInterval(timer))
// A reseller or admin brand (not the default name) replaces the litePanel screenshots.
const custom = computed(() => (!!brand.name && brand.name.toLowerCase() !== 'litepanel') || !!brandLogo.value || !!brand.color)
const points = ['Websites, mail and DNS in one place', 'Files, databases and backups', 'Secure by default, light on the server']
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
    <section class="login-brand" aria-hidden="true">
      <div class="brand"><img v-if="brandLogo" :src="brandLogo" :alt="brand.name || 'litePanel'" class="brand-logo lg" /><template v-else-if="brand.name"><span class="mark"><Logo :size="32" /></span>{{ brand.name }}</template><Logo v-else variant="full" tone="white" :size="40" /></div>
      <div class="login-pitch">
        <h1>{{ custom && brand.name ? $t('{0}: your hosting, in one fast panel', [brand.name]) : $t('Run your hosting from one fast panel') }}</h1>
        <p>{{ $t('Accounts, websites, mail and DNS in one place. Everything else is an addon.') }}</p>
      </div>
      <div v-if="!custom" class="showcase" @mouseenter="paused = true" @mouseleave="paused = false">
        <div class="showcase-frame">
          <template v-if="showcase"><img v-for="(sl, i) in slides" :key="sl.img" :src="`/showcase/${sl.img}.webp`" alt="" loading="lazy" decoding="async" :class="{ on: i === cur }" /></template>
        </div>
        <div class="showcase-bar">
          <span class="small">{{ $t(slides[cur].cap) }}</span>
          <span class="dots"><button v-for="(sl, i) in slides" :key="sl.img" type="button" tabindex="-1" :class="{ on: i === cur }" @click="cur = i" /></span>
        </div>
      </div>
      <ul v-else class="login-points"><li v-for="p in points" :key="p"><Icon name="check" :size="16" />{{ $t(p) }}</li></ul>
      <div class="small" style="color: var(--side-muted)">{{ custom ? $t('Powered by litePanel') : 'litePanel' }}</div>
    </section>
    <div class="login-side">
      <form class="login-card form" @submit.prevent="submit">
        <div class="brand"><img v-if="brandLogo" :src="brandLogo" :alt="brand.name || 'litePanel'" class="brand-logo" /><template v-else-if="brand.name"><Logo />{{ brand.name }}</template><Logo v-else variant="full" :size="32" /></div>
        <div>
          <h2>{{ $t('Sign in') }}</h2>
          <p class="muted m0">{{ $t('Use your account.') }}</p>
        </div>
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
        <button class="btn primary" :disabled="busy">{{ $t('Sign in') }}<span v-if="busy" class="spin" /><Icon v-else name="arrow" /></button>
        <div class="lang-switch">
          <button v-for="(name, code) in languages" :key="code" type="button" class="btn ghost sm" :class="{ on: code === lang }" @click="code !== lang && setLanguage(code as Lang)">{{ name }}</button>
          <button type="button" class="btn ghost sm icon" @click="toggleTheme" :aria-label="$t(isDark ? 'Light mode' : 'Dark mode')"><Icon :name="isDark ? 'sun' : 'moon'" :size="16" /></button>
        </div>
      </form>
    </div>
  </div>
</template>
