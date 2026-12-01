<script setup lang="ts">
import { t } from '../i18n'
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import FeatureIcon from '../components/FeatureIcon.vue'
import Modal from '../components/Modal.vue'
import { get, post, put, attempt, confirmAction, toast, waitTask, date } from '../api'
import { learn } from '../i18n'

const route = useRoute()
const router = useRouter()
const id = String(route.params.id)
const a = ref<any>(null)
const form = ref<Record<string, any>>({})
const busy = ref('')
const out = ref<{ title: string; text: string; ok: boolean } | null>(null)

async function load() {
  const list = await get('/addons')
  learn(list)
  a.value = list.find((x: any) => x.id === id) || null
  if (!a.value) return
  const f: Record<string, any> = {}
  for (const s of a.value.settings_schema) {
    const v = a.value.settings[s.key]
    f[s.key] = s.type === 'password' ? '' : v ?? s.default ?? (s.type === 'bool' ? false : '')
  }
  form.value = f
}
onMounted(load)

const schema = computed(() => a.value?.settings_schema || [])

async function toggle() {
  const on = !a.value.enabled
  if (!on && !(await confirmAction('Turn off addon', `Turn off ${a.value.name}? It stops reacting to accounts and domains.`, 'Turn off'))) return
  busy.value = 'toggle'
  await attempt(() => post(`/addons/${id}/enable`, { enabled: on }), on ? 'Addon turned on' : 'Addon turned off')
  busy.value = ''
  load()
}

async function save() {
  busy.value = 'save'
  let r: any
  const okd = await attempt(async () => (r = await put(`/addons/${id}/settings`, { settings: form.value })), 'Settings saved and applied')
  busy.value = ''
  if (okd) {
    if (r.log) out.value = { title: 'Settings applied', text: r.log, ok: true }
    load()
  }
}

async function run(act: any) {
  if (!READONLY.test(act.id) && !(await confirmAction(act.label, act.confirm || t('Run "{0}"? It changes this server.', [t(act.label)]), act.label))) return
  busy.value = act.id
  let r: any
  const okd = await attempt(async () => (r = await post(`/addons/${id}/actions/${act.id}`)))
  busy.value = ''
  if (okd) out.value = { title: act.label, text: r.output || 'Done. No output.', ok: r.ok }
}

async function remove() {
  if (!(await confirmAction('Remove addon', `Remove ${a.value.name}? Its uninstall script runs and its files are deleted.`, 'Remove'))) return
  busy.value = 'remove'
  let r: any
  if (!(await attempt(async () => (r = await post(`/addons/${id}/uninstall`))))) return (busy.value = '')
  const t = await waitTask(r.task)
  busy.value = ''
  if (t.status === 'done') {
    toast(`${a.value.name} was removed`)
    router.push('/addons')
  } else out.value = { title: 'Removal failed', text: t.log, ok: false }
}
// Actions that only show something run without asking; every other one asks first.
const READONLY = /^(list|info|logs?|key|status|queue|show|view)$/
</script>

<template>
  <div v-if="!a" class="card empty">{{ $t('This addon is not installed.') }} <router-link to="/addons">{{ $t('Back to addons') }}</router-link></div>
  <template v-else>
    <div class="page-head">
      <div>
        <div class="row"><FeatureIcon :look="{ logo: a.logo, icon: 'puzzle', color: '#8250df' }" :size="32" /><h1>{{ $t(a.name) }}</h1>
          <span class="badge" :class="a.enabled ? 'ok' : ''">{{ a.enabled ? $t('On') : $t('Off') }}</span></div>
        <p>{{ $t(a.description) }}</p>
        <p class="small">{{ $t('Version {0}', [a.version]) }}<template v-if="a.author"> {{ $t('· by {0}', [a.author]) }}</template> {{ $t('· installed {0}', [date(a.installed_at)]) }}<template v-if="a.homepage"> · <a :href="a.homepage" target="_blank" rel="noopener">{{ $t('Website') }}</a></template></p>
      </div>
      <div class="row">
        <button class="btn" :disabled="!!busy" @click="toggle"><Icon name="power" />{{ a.enabled ? $t('Turn off') : $t('Turn on') }}</button>
        <button class="btn danger" :disabled="!!busy" @click="remove"><span v-if="busy === 'remove'" class="spin" /><Icon v-else name="trash" />{{ $t('Remove') }}</button>
      </div>
    </div>

    <div class="grid g2">
      <form v-if="schema.length" class="card form" @submit.prevent="save">
        <h2>{{ $t('Settings') }}</h2>
        <template v-for="s in schema" :key="s.key">
          <label v-if="s.type === 'bool'" class="check"><input type="checkbox" v-model="form[s.key]" />{{ $t(s.label) }}</label>
          <label v-else class="field"><span>{{ $t(s.label) }}</span>
            <select v-if="s.type === 'select'" v-model="form[s.key]"><option v-for="o in s.options" :key="o" :value="o">{{ $t(o) }}</option></select>
            <input v-else-if="s.type === 'number'" v-model.number="form[s.key]" type="number" :min="s.min" :max="s.max" :required="s.required" step="any" />
            <input v-else-if="s.type === 'password'" v-model="form[s.key]" type="password" autocomplete="new-password" :placeholder="a.settings[s.key] ? $t('Saved. Leave empty to keep.') : ''" />
            <input v-else v-model="form[s.key]" :required="s.required" />
            <small v-if="s.help">{{ $t(s.help) }}</small>
          </label>
        </template>
        <div><button class="btn primary" :disabled="!!busy"><span v-if="busy === 'save'" class="spin" />{{ $t('Save and apply') }}</button></div>
      </form>

      <div class="stack">
        <div v-if="a.services.length" class="card">
          <h2>{{ $t('Services') }}</h2>
          <div v-for="s in a.services" :key="s.unit" class="spread" style="padding: 6px 0">
            <span class="row mono" style="gap: 8px"><span class="dot" :class="{ ok: s.active === 'active', bad: s.active === 'failed' }" />{{ s.unit }}</span>
            <span class="muted small">{{ s.active }}</span>
          </div>
        </div>
        <div v-if="a.actions.length" class="card">
          <h2>{{ $t('Actions') }}</h2>
          <div class="row">
            <button v-for="act in a.actions" :key="act.id" class="btn" :class="{ danger: act.danger }" :disabled="!!busy" @click="run(act)">
              <span v-if="busy === act.id" class="spin" />{{ $t(act.label) }}
            </button>
          </div>
        </div>
        <div class="card">
          <h2>{{ $t('What it does') }}</h2>
          <ul v-if="a.permissions.length" style="margin: 0 0 10px; padding-left: 18px"><li v-for="p in a.permissions" :key="p">{{ $t(p) }}</li></ul>
          <div v-if="a.hooks.length" class="muted small">{{ $t('Reacts to: {0}', [a.hooks.join(', ')]) }}</div>
          <div v-else class="muted small">{{ $t('Does not react to account or domain changes.') }}</div>
        </div>
      </div>
    </div>
  </template>

  <Modal v-if="out" :title="out.title" wide @close="out = null">
    <div v-if="!out.ok" class="note bad" style="margin-bottom: 12px">{{ $t('The script reported an error.') }}</div>
    <pre>{{ $tl(out.text) }}</pre>
  </Modal>
</template>
