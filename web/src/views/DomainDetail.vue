<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import Icon from '../components/Icon.vue'
import { session, get, post, attempt, toast, date, confirmAction } from '../api'

// One domain and everything about it (like DirectAdmin's domain view): its website and
// folder, certificate, DNS records, email accounts and what runs on it.
const route = useRoute()
const name = computed(() => String(route.params.name))
const dom = ref<any>(null)
const others = ref<string[]>([])
const ssl = ref<any>(null)
const dns = ref<any[]>([])
const mail = ref<any[]>([])
const app = ref<any>(null)
const git = ref<any>(null)
const run = ref<any>(null)
const busy = ref(false)
const has = (addon: string, id: string) => session.pages.some((p: any) => p.addon === addon && p.id === id)
const isUser = computed(() => session.user?.role === 'user')
const zone = computed(() => (dom.value?.kind === 'domain' ? dom.value.name : dom.value?.parent) || name.value)
const scheme = computed(() => (ssl.value?.status === 'Active' ? 'https' : 'http'))
const quiet = <T,>(p: Promise<T>) => p.catch(() => null as T)

async function load() {
  const all = await get('/domains')
  const list = Array.isArray(all) ? all : []
  dom.value = list.find((d: any) => d.name === name.value) || null
  // Subdomains with a page of their own are shown there, not here.
  others.value = list.filter((d: any) => d.name !== name.value).map((d: any) => d.name)
  if (!isUser.value) return
  const d = name.value
  const [c, r, m, a, g, n] = await Promise.all([
    has('ssl', 'certs') ? quiet(get('/pages/ssl/certs')) : null,
    has('dns', 'dns') ? quiet(get('/pages/dns/dns')) : null,
    has('mail', 'mailboxes') ? quiet(get('/pages/mail/mailboxes')) : null,
    has('apps', 'apps') ? quiet(get('/pages/apps/apps')) : null,
    has('git', 'repos') ? quiet(get('/pages/git/repos')) : null,
    has('runtimes', 'apps') ? quiet(get('/pages/runtimes/apps')) : null,
  ])
  ssl.value = (c || []).find((x: any) => x.domain === d) || null
  const z = zone.value
  const own = (n: string) => {
    const host = n.replace(/\.$/, '')
    if (host === d) return true
    if (!host.endsWith(`.${d}`)) return false
    return !others.value.some((o) => host === o || host.endsWith(`.${o}`))
  }
  dns.value = (r || []).filter((x: any) => own(x.name))
  void z
  mail.value = (m || []).filter((x: any) => String(x.address || '').endsWith(`@${d}`))
  app.value = (a || []).find((x: any) => x.id === d) || null
  git.value = (g || []).find((x: any) => x.id === d) || null
  run.value = (n || []).find((x: any) => x.domain === d) || null
}
onMounted(load)

async function getCert() {
  if (!(await confirmAction(ssl.value?.status === 'Active' ? 'Renew certificate' : 'Get a certificate', `Ask Let's Encrypt for a certificate for ${name.value}? It must point to this server. Let's Encrypt limits how often a name can be renewed, so do it only when needed: it also renews by itself.`, ssl.value?.status === 'Active' ? 'Renew' : 'Get it'))) return
  busy.value = true
  try {
    const r = await post(`/pages/ssl/certs/${encodeURIComponent(name.value)}/issue`, { inputs: {} })
    toast(r.message || 'Certificate ready')
  } catch (e: any) {
    toast(e.message, 'error')
  }
  busy.value = false
  load()
}
async function pull() {
  if (!(await confirmAction('Pull now', `Update ${name.value} from its Git repository? Files you changed by hand in that folder are replaced by the repository's.`, 'Pull'))) return
  if (await attempt(() => post(`/pages/git/repos/${encodeURIComponent(name.value)}/pull`, { inputs: {} }), 'Updated')) load()
}
</script>

<template>
  <div class="page-head">
    <div>
      <div class="muted small"><router-link to="/domains">{{ $t('Domains') }}</router-link> /</div>
      <h1>{{ name }}</h1>
      <p v-if="dom">
        <span class="badge" :class="dom.kind === 'domain' ? 'brand' : ''">{{ $t(dom.kind) }}</span>
        <span v-if="dom.parent" class="muted"> {{ $t('of {0}', [dom.parent]) }}</span>
        <span class="muted"> · {{ $t('added {0}', [date(dom.created_at)]) }}</span>
      </p>
    </div>
    <div class="row">
      <a class="btn" :href="`${scheme}://${name}/`" target="_blank" rel="noopener"><Icon name="globe" />{{ $t('Open the site') }}</a>
      <router-link v-if="isUser && session.user?.system_user" class="btn primary" :to="`/files?path=${encodeURIComponent(`sites/${name}/public`)}`"><Icon name="folder" />{{ $t('Website files') }}</router-link>
    </div>
  </div>

  <div v-if="!dom" class="note warn">{{ $t('This domain was not found.') }}</div>
  <div v-else-if="!isUser" class="note">{{ $t('This domain belongs to {0}. Use "Log in as" on the account to manage its website, email and DNS.', [dom.owner]) }}</div>

  <div v-else class="grid g2 domain-hub">
    <div v-if="has('ssl', 'certs')" class="card">
      <div class="spread"><h2><Icon name="lock" /> {{ $t('SSL certificate') }}</h2>
        <span class="badge" :class="{ ok: ssl?.status === 'Active', bad: ssl?.status === 'Expired', warn: ssl && ssl.status !== 'Active' && ssl.status !== 'Expired' }">{{ $t(ssl?.status || 'None') }}</span></div>
      <p v-if="ssl?.status === 'Active'" class="muted">{{ $t('Valid until {0}. It renews by itself.', [ssl.expires]) }}<br><span class="small">{{ ssl.names }}</span></p>
      <p v-else class="muted">{{ $t('Visitors get a warning without one. It is free and renews by itself.') }}</p>
      <button class="btn" :disabled="busy" @click="getCert"><span v-if="busy" class="spin" /><Icon v-else name="refresh" :size="15" />{{ $t(ssl?.status === 'Active' ? 'Renew now' : 'Get a certificate') }}</button>
    </div>

    <div class="card">
      <div class="spread"><h2><Icon name="apps" /> {{ $t('On this domain') }}</h2></div>
      <template v-if="app">
        <p><b>{{ app.app }} {{ app.version }}</b> <span class="muted">· {{ $t('database {0}', [app.database || '-']) }}</span></p>
        <router-link class="btn sm" to="/p/apps/apps">{{ $t('Manage the app') }}</router-link>
      </template>
      <template v-else-if="run">
        <p><b>{{ run.runtime }}</b> · {{ run.folder }} · <span class="badge" :class="run.status === 'Running' ? 'ok' : 'warn'">{{ $t(run.status) }}</span></p>
        <router-link class="btn sm" to="/p/runtimes/apps">{{ $t('Manage the app') }}</router-link>
      </template>
      <template v-else-if="git">
        <p><b>Git</b> · {{ git.url }} ({{ git.branch }})<br><span class="muted small">{{ git.commit }}</span></p>
        <button class="btn sm" @click="pull">{{ $t('Pull now') }}</button>
      </template>
      <template v-else>
        <p class="muted">{{ $t('Your website files, served from sites/{0}/public.', [name]) }}</p>
        <div class="row">
          <router-link v-if="has('apps', 'apps')" class="btn sm" to="/p/apps/apps">{{ $t('Install an app') }}</router-link>
          <router-link v-if="has('git', 'repos')" class="btn sm" to="/p/git/repos">{{ $t('Deploy from Git') }}</router-link>
          <router-link v-if="has('runtimes', 'apps')" class="btn sm" to="/p/runtimes/apps">{{ $t('Run a Node.js or Python app') }}</router-link>
        </div>
      </template>
    </div>

    <div v-if="has('mail', 'mailboxes')" class="card">
      <div class="spread"><h2><Icon name="mail" /> {{ $t('Email') }}</h2><router-link class="btn sm" to="/p/mail/mailboxes"><Icon name="plus" :size="15" />{{ $t('New email account') }}</router-link></div>
      <table v-if="mail.length"><tbody>
        <tr v-for="m in mail" :key="m.id"><td>{{ m.address }}</td><td class="muted small">{{ m.used }} / {{ m.quota }}</td></tr>
      </tbody></table>
      <p v-else class="muted">{{ $t('No email account on this domain yet.') }}</p>
    </div>

    <div v-if="has('dns', 'dns')" class="card">
      <div class="spread"><h2><Icon name="dns" /> {{ $t('DNS records') }}</h2><router-link class="btn sm" to="/p/dns/dns">{{ $t('Edit records') }}</router-link></div>
      <table v-if="dns.length"><tbody>
        <tr v-for="r in dns.slice(0, 8)" :key="r.id"><td class="mono small" style="white-space: nowrap">{{ r.type }}</td><td class="small">{{ r.name }}</td><td class="mono small long">{{ r.content }}</td></tr>
      </tbody></table>
      <p v-else class="muted">{{ $t('No DNS record here for this name.') }}</p>
      <p v-if="dns.length > 8" class="muted small">{{ $t('and {0} more', [dns.length - 8]) }}</p>
    </div>
  </div>
</template>
