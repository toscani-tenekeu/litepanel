<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import Overview from '../components/layout/Overview.vue'
import BrandIcon from '../components/BrandIcon.vue'
import Meter from '../components/Meter.vue'
import { session, get, post, del, attempt, confirmAction, date } from '../api'

const router = useRouter()
const manager = computed(() => session.user?.role !== 'user')
const list = ref<any[]>([])
const users = ref<any[]>([])
const q = ref('')
const show = ref(false)
const adding = ref(false)
const form = ref({ kind: 'domain', name: '', parent_id: null as number | null, user_id: null as number | null })

// For an account: certificates and what runs on each domain, from the addons it has.
const certs = ref<Record<string, string>>({})
const runs = ref<Record<string, { logo: string; text: string }>>({})
const ov = ref<any>(null)
const hasPage = (addon: string, id: string) => session.pages.some((p: any) => p.addon === addon && p.id === id)
async function load() {
  list.value = await get('/domains')
  if (manager.value) users.value = (await get('/accounts?role=user')).filter((u: any) => u.status === 'active')
  else {
    const quiet = (p: Promise<any>) => p.catch(() => [])
    const [ssl, apps, node, py, o] = await Promise.all([
      hasPage('ssl', 'certs') ? quiet(get('/pages/ssl/certs')) : [],
      hasPage('apps', 'apps') ? quiet(get('/pages/apps/apps')) : [],
      hasPage('runtimes', 'node') ? quiet(get('/pages/runtimes/node')) : [],
      hasPage('runtimes', 'python') ? quiet(get('/pages/runtimes/python')) : [],
      get('/overview').catch(() => null),
    ])
    certs.value = Object.fromEntries((ssl || []).map((c: any) => [c.domain, c.status]))
    const r: Record<string, { logo: string; text: string }> = {}
    for (const a of apps || []) r[a.id] = { logo: String(a.app || '').toLowerCase(), text: `${a.app} ${a.version || ''}`.trim() }
    for (const a of [...(node || []), ...(py || [])]) r[a.domain] = { logo: String(a.runtime).startsWith('Python') ? 'python' : 'nodedotjs', text: a.runtime }
    runs.value = r
    ov.value = o
  }
}
const visit = (d: any) => window.open(`${certs.value[d.name] === 'Active' ? 'https' : 'http'}://${d.name}/`, '_blank', 'noopener')
const count = (k: string) => list.value.filter((d) => d.kind === k).length
const certCount = (st: string) => Object.values(certs.value).filter((x) => x === st).length
// ?new=1 (from search): open the form at once.
const qroute = useRoute()
onMounted(async () => { await load(); if (qroute.query.new) open() })

const rows = computed(() => list.value.filter((d) => !q.value || d.name.includes(q.value.toLowerCase()) || d.owner.includes(q.value.toLowerCase())))
const owner = computed(() => (manager.value ? form.value.user_id : session.user?.id))
const parents = computed(() => list.value.filter((d) => d.kind === 'domain' && d.user_id === owner.value))

function open() {
  form.value = { kind: 'domain', name: '', parent_id: null, user_id: Number(qroute.query.user) || (users.value[0]?.id ?? null) }
  show.value = true
}

async function create() {
  const f = form.value
  const body: any = { kind: f.kind, name: f.name }
  if (f.kind !== 'domain') body.parent_id = f.parent_id
  if (manager.value) body.user_id = f.user_id
  adding.value = true
  const okd = await attempt(() => post('/domains', body), 'Domain added')
  adding.value = false
  if (okd) {
    show.value = false
    router.push(`/domains/${f.kind === 'subdomain' ? `${f.name}.${list.value.find((p) => p.id === f.parent_id)?.name}` : f.name}`)
  }
}

// Removing asks what goes with it: the site's files and the mail stay unless ticked.
const removing = ref<{ d: any; files: boolean; mail: boolean; busy: boolean } | null>(null)
function remove(d: any) {
  removing.value = { d, files: false, mail: false, busy: false }
}
async function confirmRemove() {
  const r = removing.value
  if (!r) return
  r.busy = true
  const q = `?files=${r.files ? 'true' : 'false'}&mail=${r.mail ? 'true' : 'false'}`
  if (await attempt(() => del(`/domains/${r.d.id}${q}`), 'Domain removed')) { removing.value = null; load() }
  else if (removing.value) removing.value.busy = false
}
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Domains') }}</h1><p>{{ $t('Every website name: open one to manage its site, certificate, email and DNS.') }}</p></div>
  </div>

  <Overview>
    <template #rail>
      <div class="rail-sec">
        <button class="btn primary" @click="open"><Icon name="plus" />{{ $t('Add domain') }}</button>
        <input v-model="q" class="search" :placeholder="$t('Search domains')" />
      </div>
      <div class="rail-sec">
        <h3>{{ $t('Domains') }}</h3>
        <template v-if="!manager && ov?.package">
          <div class="rail-meter"><div class="spread"><span>{{ $t('Domains') }}</span><span>{{ count('domain') }} / {{ ov.package.domains || $t('Unlimited') }}</span></div><Meter :used="count('domain')" :total="ov.package.domains || 0" /></div>
          <div class="rail-meter"><div class="spread"><span>{{ $t('Subdomains') }}</span><span>{{ count('subdomain') }} / {{ ov.package.subdomains || $t('Unlimited') }}</span></div><Meter :used="count('subdomain')" :total="ov.package.subdomains || 0" /></div>
          <div class="rail-row"><span>{{ $t('Domain aliases') }}</span><span>{{ count('alias') }} / {{ ov.package.aliases || $t('Unlimited') }}</span></div>
        </template>
        <template v-else>
          <div class="rail-row"><span>{{ $t('Domains') }}</span><span>{{ count('domain') }}</span></div>
          <div class="rail-row"><span>{{ $t('Subdomains') }}</span><span>{{ count('subdomain') }}</span></div>
          <div class="rail-row"><span>{{ $t('Domain aliases') }}</span><span>{{ count('alias') }}</span></div>
        </template>
      </div>
      <div v-if="!manager && Object.keys(certs).length" class="rail-sec">
        <h3>HTTPS</h3>
        <div class="rail-row"><span><span class="dh-dot ok inline" /> {{ $t('Secure') }}</span><span>{{ certCount('Active') }}</span></div>
        <div class="rail-row"><span><span class="dh-dot warn inline" /> {{ $t('Not secure yet') }}</span><span>{{ list.length - certCount('Active') }}</span></div>
      </div>
    </template>

    <div class="dom-grid">
      <router-link v-for="d in rows" :key="d.id" :to="`/domains/${d.name}`" class="dom-card">
        <div class="spread ai-start">
          <div style="min-width: 0">
            <div class="dom-name"><span v-if="!manager" class="dh-dot inline" :class="certs[d.name] === 'Active' ? 'ok' : 'warn'" :title="certs[d.name] === 'Active' ? 'HTTPS' : $t('Not secure yet')" />{{ d.name }}</div>
            <div class="muted small">{{ $t(d.kind) }}<template v-if="d.parent"> · {{ $t('of {0}', [d.parent]) }}</template><template v-if="manager"> · {{ d.owner }}</template></div>
          </div>
          <div class="row nowrap" style="gap: 2px">
          <button class="btn sm icon ghost" :title="$t('Open the site')" :aria-label="$t('Open the site')" @click.prevent.stop="visit(d)"><Icon name="external" :size="15" /></button>
          <button class="btn sm icon ghost danger" :title="$t('Remove')" @click.prevent.stop="remove(d)"><Icon name="trash" :size="15" /></button>
          </div>
        </div>
        <div v-if="!manager" class="dom-runs">
          <template v-if="runs[d.name]"><BrandIcon :name="runs[d.name].logo" :size="16" /><span>{{ runs[d.name].text }}</span></template>
          <template v-else><Icon name="folder" :size="15" color="#d69e00" /><span class="muted">{{ $t('Your own files') }}</span></template>
        </div>
      </router-link>
    </div>
    <div v-if="!rows.length" class="empty">
      <template v-if="list.length">{{ $t('No domain matches your search.') }}</template>
      <template v-else>{{ $t('No domains yet.') }}<div class="mt-3"><button class="btn primary" @click="open"><Icon name="plus" />{{ $t('Add domain') }}</button></div></template>
    </div>
  </Overview>

  <Modal v-if="removing" :title="$t('Remove {0}', [removing.d.name])" @close="removing = null">
    <div class="form">
      <p class="m0">{{ $t('The domain stops answering: its site, certificate and DNS zone are removed.') }}<template v-if="removing.d.kind === 'domain'"> {{ $t('Its subdomains and aliases are removed too.') }}</template></p>
      <label class="check"><input v-model="removing.files" type="checkbox" /><span><b>{{ $t('Also delete the site files') }}</b><small>{{ $t('Its folder in sites/. Unticked, the files stay in the home folder.') }}</small></span></label>
      <label class="check"><input v-model="removing.mail" type="checkbox" /><span><b>{{ $t('Also delete the email') }}</b><small>{{ $t('Every mailbox of this domain and the messages in it. Unticked, the messages stay in ~/mail.') }}</small></span></label>
      <p v-if="removing.files || removing.mail" class="error-text m0">{{ $t('This cannot be undone.') }}</p>
    </div>
    <template #foot>
      <button class="btn" @click="removing = null">{{ $t('Cancel') }}</button>
      <button class="btn danger solid" :disabled="removing.busy" @click="confirmRemove"><span v-if="removing.busy" class="spin" />{{ $t('Remove') }}</button>
    </template>
  </Modal>

  <Modal v-if="show" :title="$t('Add domain')" @close="show = false">
    <form id="dom" class="form" @submit.prevent="create">
      <label v-if="manager" class="field"><span>{{ $t('Account') }}</span>
        <select v-model="form.user_id" required @change="form.parent_id = null">
          <option v-for="u in users" :key="u.id" :value="u.id">{{ u.username }}</option>
        </select>
        <small v-if="!users.length">{{ $t('Create a user account first.') }}</small>
      </label>
      <label class="field"><span>{{ $t('Type') }}</span>
        <select v-model="form.kind">
          <option value="domain">{{ $t('Domain') }}</option>
          <option value="subdomain">{{ $t('Subdomain') }}</option>
          <option value="alias">{{ $t('Alias (another name for a domain)') }}</option>
        </select>
      </label>
      <label v-if="form.kind !== 'domain'" class="field"><span>{{ form.kind === 'alias' ? $t('Alias of') : $t('Parent domain') }}</span>
        <select v-model="form.parent_id" required>
          <option v-for="p in parents" :key="p.id" :value="p.id">{{ p.name }}</option>
        </select>
        <small v-if="!parents.length">{{ $t('Add a domain first.') }}</small>
      </label>
      <label class="field"><span>{{ form.kind === 'subdomain' ? $t('Subdomain') : $t('Domain name') }}</span>
        <input v-model="form.name" required :placeholder="form.kind === 'subdomain' ? 'blog' : 'example.com'" autocomplete="off" />
        <small v-if="form.kind === 'subdomain' && form.parent_id">Becomes {{ form.name || 'blog' }}.{{ parents.find((p) => p.id === form.parent_id)?.name }}</small>
      </label>
    </form>
    <template #foot>
      <button class="btn" @click="show = false">{{ $t('Cancel') }}</button>
      <button class="btn primary" form="dom" :disabled="adding"><span v-if="adding" class="spin" />{{ $t('Add') }}</button>
    </template>
  </Modal>
</template>
