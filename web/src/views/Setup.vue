<script setup lang="ts">
import { ref, computed, onMounted } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { brand, brandLogo, customName } from '../brand'
import Logo from '../components/Logo.vue'
import Icon from '../components/Icon.vue'
import { isDark, toggleTheme } from '../theme'
import { get, post, put, loadSession, waitTask } from '../api'
import { languages, lang, setLanguage, learn, type Lang } from '../i18n'

const route = useRoute()
const router = useRouter()
const token = String(route.params.token || '')

// 0 admin, 1 hostname and HTTPS, 2 existing services, 3 addons, 4 done
const step = ref(-1)
const names = ['Admin account', 'Hostname and HTTPS', 'Existing services', 'Addons', 'Done']
const error = ref('')
const busy = ref(false)

// Step 0
const username = ref('admin')
const email = ref('')
const password = ref('')
const password2 = ref('')

// Step 1
const hostname = ref('')
const detectedHost = ref('')
const wantTls = ref(false)
const tlsEmail = ref('')
const port = ref(8899)

// Step 2 and 3
const found = ref<any[]>([])
const installed = ref<string[]>([])
const catalog = ref<any[] | null>(null)
const catalogError = ref('')
const adopt = ref<Record<string, boolean>>({})
const picked = ref<Record<string, boolean>>({})
const recommended = ref<string[]>([])

// Step 4
const results = ref<{ id: string; name: string; state: 'wait' | 'run' | 'ok' | 'bad'; note?: string }[]>([])
const redirectTo = ref('')

const groups: Record<string, string> = { web: 'Web server', database: 'Database', mail: 'Mail', dns: 'DNS', firewall: 'Firewall' }

onMounted(async () => {
  try {
    const r = await get(`/setup/check/${encodeURIComponent(token)}`)
    hostname.value = detectedHost.value = r.hostname
    step.value = 0
  } catch (e: any) {
    // The page was reloaded after the admin account was created: carry on where it stopped.
    if (await resume()) return
    error.value = e.message
    step.value = -2
  }
})

async function resume() {
  try {
    await loadSession()
    await loadServer()
    return true
  } catch {
    return false
  }
}

// What the steps after the admin account need.
async function loadServer() {
  const d = await get('/setup/detect')
  found.value = d.services
  installed.value = d.installed
  recommended.value = d.recommended
  port.value = d.port
  hostname.value ||= d.hostname
  detectedHost.value ||= d.hostname
  step.value = 1
  // The catalog can be slow or unreachable: load it in the background.
  get('/addons/catalog').then((c) => { catalog.value = c.addons || []; learn(catalog.value); for (const id of recommended.value) picked.value[id] = true }).catch((e) => { catalog.value = []; catalogError.value = e.message })
}

const addonInfo = (id: string) => (catalog.value || []).find((c) => c.id === id)
const adoptable = (s: any) => !!s.addon && !!addonInfo(s.addon) && !installed.value.includes(s.addon)
const managed = (s: any) => !!s.addon && installed.value.includes(s.addon)
const claimed = computed(() => new Set(found.value.filter((s) => s.addon).map((s) => s.addon as string)))
const offered = computed(() => (catalog.value || []).filter((c) => recommended.value.includes(c.id) && !installed.value.includes(c.id) && !claimed.value.has(c.id)))

async function createAdmin() {
  error.value = ''
  if (password.value !== password2.value) {
    error.value = 'The two passwords are not the same'
    return
  }
  busy.value = true
  try {
    await post(`/setup/admin/${encodeURIComponent(token)}`, { username: username.value, email: email.value, password: password.value })
    password.value = password2.value = ''
    await loadSession()
    await loadServer()
  } catch (e: any) {
    error.value = e.message
  } finally {
    busy.value = false
  }
}

async function saveHost() {
  error.value = ''
  busy.value = true
  try {
    const h = hostname.value.trim().toLowerCase()
    // Only touch the hostname when it was changed here.
    if (h && h !== detectedHost.value) await put('/settings', { hostname: h })
    detectedHost.value = h || detectedHost.value
    step.value = 2
  } catch (e: any) {
    error.value = e.message
  } finally {
    busy.value = false
  }
}

async function finish() {
  step.value = 4
  const list: typeof results.value = []
  for (const s of found.value) if (adopt.value[s.unit] && adoptable(s) && !list.some((r) => r.id === s.addon)) list.push({ id: s.addon, name: addonInfo(s.addon)?.name || s.addon, state: 'wait' })
  for (const a of offered.value) if (picked.value[a.id] && !list.some((r) => r.id === a.id)) list.push({ id: a.id, name: a.name, state: 'wait' })
  results.value = list
  // Work on the reactive entries, so the list updates as each addon finishes.
  for (const r of results.value) {
    r.state = 'run'
    try {
      const t = await post(`/addons/${r.id}/install`, { registry: addonInfo(r.id)?.registry })
      const done = await waitTask(t.task)
      r.state = done.status === 'done' ? 'ok' : 'bad'
      if (r.state === 'bad') r.note = String(done.log || '').split('\n').filter(Boolean).slice(-2).join(' ')
    } catch (e: any) {
      r.state = 'bad'
      r.note = e.message
    }
  }
  if (wantTls.value && hostname.value) {
    results.value.push({ id: 'https', name: 'HTTPS certificate', state: 'run', note: '' })
    const r = results.value[results.value.length - 1]
    try {
      const t = await post('/settings/tls', { domain: hostname.value.trim().toLowerCase(), email: tlsEmail.value })
      try {
        const done = await waitTask(t.task)
        r.state = done.status === 'done' ? 'ok' : 'bad'
        if (r.state === 'bad') r.note = String(done.log || '').split('\n').filter(Boolean).slice(-2).join(' ')
      } catch {
        // The panel restarts on HTTPS as soon as the certificate is in place.
        r.state = 'ok'
      }
      if (r.state === 'ok') redirectTo.value = `https://${hostname.value.trim().toLowerCase()}:${port.value}/`
    } catch (e: any) {
      r.state = 'bad'
      r.note = e.message
    }
  }
}

const working = computed(() => step.value === 4 && results.value.some((r) => r.state === 'wait' || r.state === 'run'))

function open() {
  if (redirectTo.value) location.href = redirectTo.value
  else router.push('/')
}
</script>

<template>
  <div class="login">
    <section class="login-brand" aria-hidden="true">
      <div class="brand"><img v-if="brandLogo" :src="brandLogo" :alt="brand.name || 'litePanel'" class="brand-logo lg" /><template v-else-if="customName"><span class="mark"><Logo :size="32" /></span>{{ brand.name }}</template><Logo v-else variant="full" tone="white" :size="40" /></div>
      <div>
        <h1>{{ $t('Set up your server.') }}</h1>
        <p>{{ $t('Create the admin account, pick what litePanel should look after, and you are done. Nothing that already runs is changed unless you say so.') }}</p>
      </div>
      <div class="small" style="color: var(--side-muted)">litePanel</div>
    </section>
    <div class="login-side">
      <div class="login-card setup-card">
        <div class="brand"><img v-if="brandLogo" :src="brandLogo" :alt="brand.name || 'litePanel'" class="brand-logo" /><template v-else-if="customName"><Logo />{{ brand.name }}</template><Logo v-else variant="full" :size="32" /></div>

        <div v-if="step === -1" class="muted row"><span class="spin" />{{ $t('Checking the setup link...') }}</div>

        <div v-else-if="step === -2" class="form">
          <h2>{{ $t('Setup link') }}</h2>
          <div class="note bad">{{ $t(error) }}</div>
          <router-link class="btn" to="/login">{{ $t('Sign in') }}<Icon name="chevron" /></router-link>
        </div>

        <template v-else>
          <ol class="setup-steps" :aria-label="$t('Steps')">
            <li v-for="(n, i) in names" :key="n" :class="{ on: i === step, done: i < step }"><span class="dot" :class="{ ok: i < step }" />{{ $t(n) }}</li>
          </ol>

          <form v-if="step === 0" class="form" @submit.prevent="createAdmin">
            <div>
              <h2>{{ $t('Admin account') }}</h2>
              <p class="muted" style="margin: 0">{{ $t('You will sign in with this account.') }}</p>
            </div>
            <label class="field"><span>{{ $t('Username') }}</span><input v-model="username" autocomplete="username" required /></label>
            <label class="field"><span>{{ $t('Email') }}</span><input v-model="email" type="email" autocomplete="email" required /></label>
            <label class="field"><span>{{ $t('Password') }}</span><input v-model="password" type="password" autocomplete="new-password" minlength="10" required /><small>{{ $t('At least 10 characters.') }}</small></label>
            <label class="field"><span>{{ $t('Repeat the password') }}</span><input v-model="password2" type="password" autocomplete="new-password" required /></label>
            <div v-if="error" class="note bad">{{ $t(error) }}</div>
            <button class="btn primary" :disabled="busy">{{ $t('Create the account') }}<span v-if="busy" class="spin" /><Icon v-else name="chevron" /></button>
          </form>

          <form v-else-if="step === 1" class="form" @submit.prevent="saveHost">
            <div>
              <h2>{{ $t('Hostname and HTTPS') }}</h2>
              <p class="muted" style="margin: 0">{{ $t('The name of this server. Leave it as it is if it is already right.') }}</p>
            </div>
            <label class="field"><span>{{ $t('Hostname') }}</span><input v-model="hostname" autocomplete="off" required /><small>{{ $t('Detected: {0}', [detectedHost]) }}</small></label>
            <label class="check"><input v-model="wantTls" type="checkbox" />{{ $t('Get an HTTPS certificate for the panel (Let\'s Encrypt)') }}</label>
            <template v-if="wantTls">
              <label class="field"><span>{{ $t('Email for expiry notices (optional)') }}</span><input v-model="tlsEmail" type="email" /></label>
              <div class="note warn">{{ $t('{0} must already point to this server and port 80 must be open. The certificate is requested at the end, then the panel restarts on HTTPS.', [hostname]) }}</div>
            </template>
            <div v-if="error" class="note bad">{{ $t(error) }}</div>
            <div class="setup-actions"><button class="btn primary" :disabled="busy">{{ $t('Continue') }}<span v-if="busy" class="spin" /><Icon v-else name="chevron" /></button></div>
          </form>

          <div v-else-if="step === 2" class="form">
            <div>
              <h2>{{ $t('Existing services') }}</h2>
              <p class="muted" style="margin: 0">{{ $t('This is what already runs on this server. Adopting installs the matching addon so litePanel can manage it. Skip anything you want left alone.') }}</p>
            </div>
            <div v-if="!found.length" class="note">{{ $t('No web server, database, mail, DNS or firewall service was found. A clean server.') }}</div>
            <ul v-else class="setup-list">
              <li v-for="s in found" :key="s.unit">
                <span class="dot" :class="{ ok: s.active }" :title="s.active ? $t('Running') : $t('Not running')" />
                <div class="grow">
                  <div class="strong">{{ s.name }}</div>
                  <div class="muted small">{{ $t(groups[s.kind]) }} · {{ s.unit }} · {{ s.active ? $t('Running') : $t('Not running') }}</div>
                </div>
                <span v-if="managed(s)" class="badge ok">{{ $t('Managed') }}</span>
                <span v-else-if="adoptable(s)" class="seg">
                  <button type="button" :class="{ on: !adopt[s.unit] }" @click="adopt[s.unit] = false">{{ $t('Skip') }}</button>
                  <button type="button" :class="{ on: adopt[s.unit] }" @click="adopt[s.unit] = true">{{ $t('Adopt') }}</button>
                </span>
                <span v-else class="muted small">{{ catalog === null && s.addon ? $t('Loading...') : $t('No addon yet') }}</span>
              </li>
            </ul>
            <div v-if="catalogError" class="note warn">{{ $t('The addon catalog could not be loaded ({0}). You can add addons later from the Addons page.', [catalogError]) }}</div>
            <div class="setup-actions"><button class="btn primary" @click="step = 3">{{ $t('Continue') }}<Icon name="chevron" /></button></div>
          </div>

          <div v-else-if="step === 3" class="form">
            <div>
              <h2>{{ $t('Addons') }}</h2>
              <p class="muted" style="margin: 0">{{ $t('A few recommended addons. You can add more later from the Addons page.') }}</p>
            </div>
            <div v-if="catalog === null" class="muted row"><span class="spin" />{{ $t('Loading the catalog...') }}</div>
            <div v-else-if="!offered.length" class="note">{{ $t('Nothing more to suggest.') }}</div>
            <ul v-else class="setup-list">
              <li v-for="a in offered" :key="a.id">
                <input :id="'a-' + a.id" v-model="picked[a.id]" type="checkbox" />
                <label :for="'a-' + a.id" class="grow">
                  <div class="strong">{{ a.name }}</div>
                  <div class="muted small">{{ a.description }}</div>
                </label>
              </li>
            </ul>
            <div class="setup-actions"><button class="btn primary" @click="finish">{{ $t('Finish setup') }}<Icon name="chevron" /></button></div>
          </div>

          <div v-else class="form">
            <div>
              <h2>{{ working ? $t('Setting up...') : $t('All set') }}</h2>
              <p class="muted" style="margin: 0">{{ working ? $t('This can take a few minutes. Keep this page open.') : $t('litePanel is ready. You are signed in.') }}</p>
            </div>
            <ul v-if="results.length" class="setup-list">
              <li v-for="r in results" :key="r.id">
                <span v-if="r.state === 'run'" class="spin" />
                <span v-else class="dot" :class="{ ok: r.state === 'ok', bad: r.state === 'bad' }" />
                <div class="grow">
                  <div class="strong">{{ $t(r.name) }}</div>
                  <div v-if="r.note" class="muted small">{{ r.note }}</div>
                </div>
                <span class="muted small">{{ r.state === 'ok' ? $t('Done') : r.state === 'bad' ? $t('Failed') : r.state === 'run' ? $t('Working') : $t('Waiting') }}</span>
              </li>
            </ul>
            <div v-else class="note ok">{{ $t('No addons were selected.') }}</div>
            <div class="setup-actions"><button class="btn primary" :disabled="working" @click="open">{{ $t('Open the panel') }}<span v-if="working" class="spin" /><Icon v-else name="chevron" /></button></div>
          </div>
        </template>

        <div class="lang-switch">
          <button v-for="(name, code) in languages" :key="code" type="button" class="btn ghost sm" :class="{ on: code === lang }" @click="code !== lang && setLanguage(code as Lang)">{{ name }}</button>
          <button type="button" class="btn ghost sm icon" @click="toggleTheme" :aria-label="$t(isDark ? 'Light mode' : 'Dark mode')"><Icon :name="isDark ? 'sun' : 'moon'" :size="16" /></button>
        </div>
      </div>
    </div>
  </div>
</template>
