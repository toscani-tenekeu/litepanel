<script setup lang="ts">
import { t } from '../i18n'
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import FeatureIcon from '../components/FeatureIcon.vue'
import BrandIcon from '../components/BrandIcon.vue'
import { lookFor } from '../look'
import { logoFor } from '../logos'
import Modal from '../components/Modal.vue'
import { session, get, post, del, attempt, confirmAction, loadSession, toast, copy } from '../api'

// A page an addon offers to hosting accounts, drawn from its manifest:
// a table, a create form and row actions.
const route = useRoute()
const router = useRouter()
const addon = String(route.params.addon)
const res = String(route.params.res)
const page = computed(() => session.pages.find((p: any) => p.addon === addon && p.id === res))
const rows = ref<any[]>([])
const loading = ref(true)
const error = ref('')
const form = ref<{ title: string; fields: any[]; values: Record<string, any>; submit: (v: any) => Promise<any> } | null>(null)
const busy = ref(false)
const message = ref('')
const acting = ref('')

// The domain this page was opened from (?domain=), the search and the sort; all kept in the URL.
const ctx = computed(() => String(route.query.domain || ''))
const q = ref(String(route.query.q || ''))
const sort = ref(String(route.query.sort || ''))
const desc = ref(route.query.dir === 'desc')
function sync() {
  const query: Record<string, any> = { ...route.query, q: q.value || undefined, sort: sort.value || undefined, dir: sort.value && desc.value ? 'desc' : undefined }
  router.replace({ query })
}
const setCtx = (d: string) => router.replace({ query: { ...route.query, domain: d || undefined } })
function sortBy(k: string) {
  if (sort.value === k) desc.value = !desc.value
  else { sort.value = k; desc.value = false }
  sync()
}
// A row belongs to a domain when a domain field equals it, or any value equals it, ends with .name or @name.
const inDomain = (r: any, d: string) => {
  if (r.domain != null && String(r.domain) === d) return true
  return Object.values(r).some((v) => {
    if (typeof v !== 'string') return false
    const x = v.replace(/\.$/, '').toLowerCase()
    return x === d || x.endsWith(`.${d}`) || x.endsWith(`@${d}`)
  })
}
const shown = computed(() => {
  let l = rows.value || []
  if (ctx.value) l = l.filter((r) => inDomain(r, ctx.value.toLowerCase()))
  const n = q.value.trim().toLowerCase()
  if (n) l = l.filter((r) => (page.value?.columns || []).some((c: any) => String(r[c.key] ?? '').toLowerCase().includes(n)))
  const k = sort.value
  if (k) l = [...l].sort((a, b) => String(a[k] ?? '').localeCompare(String(b[k] ?? ''), undefined, { numeric: true }) * (desc.value ? -1 : 1))
  return l
})

async function load() {
  loading.value = true
  error.value = ''
  try {
    rows.value = await get(`/pages/${addon}/${res}`)
  } catch (e: any) {
    error.value = e.message
  } finally {
    loading.value = false
  }
}
onMounted(async () => {
  if (!page.value) await loadSession()
  load()
})

function defaults(fields: any[]) {
  const v: Record<string, any> = {}
  for (const f of fields) v[f.key] = f.default ?? (f.type === 'bool' ? false : f.type === 'domain' ? (ctx.value && page.value?.domains?.includes(ctx.value) ? ctx.value : page.value?.domains?.[0] ?? '') : '')
  return v
}

async function openCreate() {
  const p = page.value
  if (!p.fields?.length) {
    // Nothing to fill in: ask, then run.
    if (p.create_confirm && !(await confirmAction(p.create_label || 'Confirm', p.create_confirm, p.create_label || 'Continue'))) return
    let r: any
    if (await attempt(async () => (r = await post(`/pages/${addon}/${res}`, { inputs: {} })))) {
      if (r?.message) message.value = r.message
      load()
    }
    return
  }
  form.value = { title: p.create_label || 'New', fields: p.fields, values: defaults(p.fields), submit: (v) => post(`/pages/${addon}/${res}`, { inputs: v }) }
}

// An action with "when = key=value" shows only on rows where that field has that value.
const shows = (a: any, r: any) => {
  if (!a.when) return true
  const i = a.when.indexOf('=')
  return i > 0 && String(r[a.when.slice(0, i)] ?? '') === a.when.slice(i + 1)
}
// Short state words get a coloured dot (running, stopped, failed...).
const OK = /^(running|active|on|online|enabled|up|valid|ok|healthy|started)$/i
const BAD = /^(failed|error|down|expired|invalid|unhealthy|crashed)$/i
const OFF = /^(stopped|exited|inactive|off|disabled|paused|frozen|dead|offline)$/i
const tone = (v: any) => (typeof v !== 'string' ? '' : OK.test(v) ? 'ok' : BAD.test(v) ? 'bad' : OFF.test(v) ? 'off' : '')
// Cell words (Running, Expiring...) use the addon's translations; colour still keys off the English value.
const cell = (v: any) => (typeof v === 'string' ? t(v) : (v ?? ''))
// Web addresses open in a new tab; a page may lift one up as its main button.
const isUrl = (v: any) => typeof v === 'string' && /^https?:\/\/\S+$/.test(v)
const openUrl = computed(() => {
  const k = page.value?.open?.key
  const v = k && rows.value?.[0]?.[k]
  return isUrl(v) ? v : ''
})

async function runAction(row: any, a: any) {
  if (acting.value) return
  acting.value = row.id + '/' + a.id
  try { await runAction1(row, a) } finally { acting.value = '' }
}
async function runAction1(row: any, a: any) {
  // One-click sign-in: the tab opens now (browsers block it later), the address follows.
  if (a.open) {
    const w = window.open('about:blank', '_blank')
    try {
      const r: any = await post(`/pages/${addon}/${res}/${encodeURIComponent(row.id)}/${a.id}`, { inputs: {} })
      const url = String(r.message || '').trim()
      if (w && /^https?:\/\//.test(url)) w.location.href = url
      else { w?.close(); if (url) toast(url, 'error') }
    } catch (e: any) { w?.close(); toast(e.message, 'error') }
    return
  }
  if (a.fields?.length) {
    form.value = { title: a.label, fields: a.fields, values: defaults(a.fields), submit: (v) => post(`/pages/${addon}/${res}/${encodeURIComponent(row.id)}/${a.id}`, { inputs: v }) }
    return
  }
  if (!READONLY.test(a.id) && !(await confirmAction(a.label, a.confirm || t('{0} for {1}?', [t(a.label), row.label || row.name || row.id]), a.label))) return
  let r: any
  if (await attempt(async () => (r = await post(`/pages/${addon}/${res}/${encodeURIComponent(row.id)}/${a.id}`, { inputs: {} })))) {
    if (r.message) message.value = r.message
    load()
  }
}

async function submit() {
  if (!form.value) return
  busy.value = true
  let r: any
  const okd = await attempt(async () => (r = await form.value!.submit(form.value!.values)))
  busy.value = false
  if (okd) {
    form.value = null
    if (r?.message) message.value = r.message
    load()
  }
}

async function remove(row: any) {
  const text = page.value.delete_confirm || t('Delete {0}? This cannot be undone.', [row.label || row.id])
  if (!(await confirmAction('Delete', text, 'Delete'))) return
  let r: any
  if (await attempt(async () => (r = await del(`/pages/${addon}/${res}/${encodeURIComponent(row.id)}`)), 'Deleted')) {
    if (r?.message) message.value = r.message
    load()
  }
}
// Actions that only show something run without asking; every other one asks first.
const READONLY = /^(list|info|logs?|key|status|queue|show|view)$/
</script>

<template>
  <div v-if="!page" class="card empty">{{ $t('This page is not available. The addon may have been turned off.') }}</div>
  <template v-else>
    <div class="page-head">
      <div class="row" style="gap: 14px; flex-wrap: nowrap; align-items: flex-start">
        <FeatureIcon class="mt-1" :look="lookFor(`${page.addon}/${page.id}`, page.icon || 'puzzle', page.logo)" :size="34" />
        <div><h1>{{ $t(page.label) }}</h1><p>{{ $t(page.description) }}</p></div>
      </div>
      <div class="row">
        <button class="btn ghost icon" :title="$t('Refresh')" @click="load"><Icon name="refresh" /></button>
        <a v-if="openUrl" :href="openUrl" target="_blank" rel="noopener" class="btn primary"><Icon name="external" />{{ $t(page.open.label) }}</a>
        <button v-if="page.can_create" class="btn primary" @click="openCreate"><Icon name="plus" />{{ $t(page.create_label || 'New') }}</button>
      </div>
    </div>
    <div v-if="message" class="note ok spread mb-4">
      <pre style="background: none; border: 0; padding: 0; margin: 0; color: inherit">{{ $tl(message) }}</pre>
      <div class="row nowrap">
        <button class="btn sm ghost icon" :title="$t('Copy')" :aria-label="$t('Copy')" @click="copy(message)"><Icon name="copy" :size="14" /></button>
        <button class="btn sm ghost icon" :aria-label="$t('Close')" @click="message = ''"><Icon name="x" :size="14" /></button>
      </div>
    </div>
    <div class="row mb-4">
      <input v-model="q" class="search" type="search" :placeholder="$t('Search')" :aria-label="$t('Search')" @input="sync" />
      <span v-if="ctx" class="badge brand">{{ $t('Showing {0}', [ctx]) }} · <a href="#" @click.prevent="setCtx('')">{{ $t('Show all') }}</a></span>
    </div>
    <div class="card flush">
      <div v-if="error" class="note bad" style="margin: 14px 18px">{{ $tl(error) }}</div>
      <div class="table-wrap">
        <table>
          <thead><tr><th v-for="c in page.columns" :key="c.key" class="pointer" :aria-sort="sort === c.key ? (desc ? 'descending' : 'ascending') : 'none'" @click="sortBy(c.key)">{{ $t(c.label) }}<Icon v-if="sort === c.key" name="chevron" :size="14" class="sort-ico" :class="{ up: !desc }" /></th><th></th></tr></thead>
          <tbody>
            <tr v-for="r in shown" :key="r.id">
              <td v-for="(c, i) in page.columns" :key="c.key" :class="{ mono: i > 0 && String(r[c.key] ?? '').length > 24, long: String(r[c.key] ?? '').length > 60 }">
                <span v-if="c.logo && logoFor(String(r[c.key] || '').split(' ')[0])" class="row gap-2 nowrap"><BrandIcon :name="String(r[c.key]).split(' ')[0]" :size="18" /><b v-if="i === 0">{{ r[c.key] }}</b><template v-else>{{ r[c.key] }}</template></span>
                <span v-else-if="tone(r[c.key])" class="badge" :class="tone(r[c.key])">{{ $t(r[c.key]) }}</span>
                <a v-else-if="isUrl(r[c.key])" :href="r[c.key]" target="_blank" rel="noopener" class="ext-link">{{ r[c.key] }}<Icon name="external" :size="14" /></a>
                <b v-else-if="i === 0">{{ cell(r[c.key]) }}</b><template v-else>{{ cell(r[c.key]) }}</template>
                <button v-if="c.copy && r[c.key]" class="btn sm icon ghost copy-btn" :title="$t('Copy')" @click="copy(String(r[c.key]))"><Icon name="copy" :size="14" /></button>
              </td>
              <td class="actions">
                <router-link v-if="page.addon === 'vps'" class="btn sm primary" :to="`/terminal?target=vps:${r.id}`"><Icon name="terminal" :size="15" />{{ $t('Console') }}</router-link>
                <button v-for="a in page.row_actions.filter((x: any) => shows(x, r))" :key="a.id" class="btn sm" :class="{ danger: a.danger, icon: a.icon, ghost: a.icon }" :disabled="!!acting" :title="$t(a.label)" :aria-label="$t(a.label)" @click="runAction(r, a)"><span v-if="acting === r.id + '/' + a.id" class="spin" /><Icon v-else-if="a.icon" :name="a.icon" :size="16" /><template v-else>{{ $t(a.label) }}</template></button>
                <button v-if="page.can_delete && r.deletable !== false" class="btn sm ghost icon danger" :title="$t('Delete')" @click="remove(r)"><Icon name="trash" :size="15" /></button>
              </td>
            </tr>
          </tbody>
        </table>
        <div v-if="loading" class="empty"><span class="spin" /></div>
        <div v-else-if="!shown.length && !error" class="empty">{{ rows.length ? $t('Nothing matches.') : $t('Nothing here yet.') }}<div v-if="!rows.length && page.can_create" class="mt-3"><button class="btn primary" @click="openCreate"><Icon name="plus" />{{ $t(page.create_label || 'New') }}</button></div></div>
      </div>
    </div>
    <p class="muted small">{{ $t('Provided by the {0} addon.', [$t(page.addon_name)]) }}</p>
  </template>

  <Modal v-if="form" :title="form.title" @close="form = null">
    <form id="apf" class="form" @submit.prevent="submit">
      <template v-for="f in form.fields" :key="f.key">
        <label v-if="f.type === 'bool'" class="check"><input type="checkbox" v-model="form.values[f.key]" />{{ $t(f.label) }}</label>
        <label v-else class="field"><span>{{ $t(f.label) }}</span>
          <select v-if="f.type === 'select'" v-model="form.values[f.key]" :required="f.required"><option v-for="o in f.options" :key="o" :value="o">{{ $t(o) }}</option></select>
          <select v-else-if="f.type === 'domain'" v-model="form.values[f.key]" :required="f.required"><option v-for="d in page?.domains" :key="d" :value="d">{{ d }}</option></select>
          <textarea v-else-if="f.type === 'textarea'" v-model="form.values[f.key]" :required="f.required" :placeholder="f.placeholder" rows="14" class="mono" spellcheck="false" />
          <input v-else-if="f.type === 'number'" v-model.number="form.values[f.key]" type="number" :min="f.min" :max="f.max" :required="f.required" />
          <input v-else-if="f.type === 'password'" v-model="form.values[f.key]" type="password" autocomplete="new-password" :required="f.required" :placeholder="f.placeholder" />
          <input v-else v-model="form.values[f.key]" :required="f.required" :placeholder="f.placeholder" :maxlength="f.max_length || 255" />
          <small v-if="f.help">{{ $t(f.help) }}</small>
        </label>
      </template>
    </form>
    <template #foot>
      <button class="btn" @click="form = null">{{ $t('Cancel') }}</button>
      <button class="btn primary" form="apf" :disabled="busy"><span v-if="busy" class="spin" />{{ $t('Save') }}</button>
    </template>
  </Modal>
</template>
