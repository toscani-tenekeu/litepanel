<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import Icon from '../components/Icon.vue'
import { session, get, post, attempt, toast, date, confirmAction } from '../api'

// One domain and everything about it, like DirectAdmin's domain view: its status at a
// glance, every tool that applies to it, then its certificate, apps, email and DNS.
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
const php = ref<any>(null)
const visits = ref<any>(null)
const busy = ref(false)
const loading = ref(true)
const has = (addon: string, id: string) => session.pages.some((p: any) => p.addon === addon && p.id === id)
const isUser = computed(() => session.user?.role === 'user')
const scheme = computed(() => (ssl.value?.status === 'Active' ? 'https' : 'http'))
const quiet = <T,>(p: Promise<T>) => p.catch(() => null as T)

async function load() {
  loading.value = true
  const all = await get('/domains')
  const list = Array.isArray(all) ? all : []
  dom.value = list.find((d: any) => d.name === name.value) || null
  // Subdomains with a page of their own are shown there, not here.
  others.value = list.filter((d: any) => d.name !== name.value).map((d: any) => d.name)
  if (!isUser.value) return (loading.value = false)
  const d = name.value
  const [c, r, m, a, g, n, p, v] = await Promise.all([
    has('ssl', 'certs') ? quiet(get('/pages/ssl/certs')) : null,
    has('dns', 'dns') ? quiet(get('/pages/dns/dns')) : null,
    has('mail', 'mailboxes') ? quiet(get('/pages/mail/mailboxes')) : null,
    has('apps', 'apps') ? quiet(get('/pages/apps/apps')) : null,
    has('git', 'repos') ? quiet(get('/pages/git/repos')) : null,
    has('runtimes', 'apps') ? quiet(get('/pages/runtimes/apps')) : null,
    has('php', 'versions') ? quiet(get('/pages/php/versions')) : null,
    has('stats', 'visitors') ? quiet(get('/pages/stats/visitors')) : null,
  ])
  ssl.value = (c || []).find((x: any) => x.domain === d) || null
  const own = (n: string) => {
    const host = n.replace(/\.$/, '')
    if (host === d) return true
    if (!host.endsWith(`.${d}`)) return false
    return !others.value.some((o) => host === o || host.endsWith(`.${o}`))
  }
  dns.value = (r || []).filter((x: any) => own(x.name))
  mail.value = (m || []).filter((x: any) => String(x.address || '').endsWith(`@${d}`))
  app.value = (a || []).find((x: any) => x.id === d) || null
  git.value = (g || []).find((x: any) => x.id === d) || null
  run.value = (n || []).find((x: any) => x.domain === d) || null
  php.value = (p || []).find((x: any) => x.domain === d) || null
  visits.value = (v || []).find((x: any) => x.domain === d) || null
  loading.value = false
}
onMounted(load)
watch(name, load)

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

// The website: what runs on it, in one line.
const runs = computed(() =>
  app.value ? `${app.value.app} ${app.value.version || ''}`.trim() : run.value ? run.value.runtime : git.value ? 'Git deploy' : 'Your own files',
)
const sslTone = computed(() => (ssl.value?.status === 'Active' ? 'ok' : ssl.value?.status === 'Expired' ? 'bad' : 'warn'))

// Every tool that applies to a domain, when the account has it.
const tools = computed(() =>
  [
    session.user?.system_user && !session.features_off?.includes('files') && { to: `/files?path=${encodeURIComponent(`sites/${name.value}/public`)}`, icon: 'folder', label: 'Website files' },
    has('php', 'versions') && { to: '/p/php/versions', icon: 'sliders', label: 'PHP version' },
    has('ssl', 'certs') && { to: '/p/ssl/certs', icon: 'lock', label: 'SSL certificate' },
    has('nginx', 'redirects') && { to: '/p/nginx/redirects', icon: 'arrow', label: 'Redirects' },
    has('nginx', 'protected') && { to: '/p/nginx/protected', icon: 'key', label: 'Protected folders' },
    has('nginx', 'errorpages') && { to: '/p/nginx/errorpages', icon: 'file', label: 'Error pages' },
    has('mail', 'mailboxes') && { to: '/p/mail/mailboxes', icon: 'mail', label: 'Email accounts' },
    has('mail', 'forwarders') && { to: '/p/mail/forwarders', icon: 'arrow', label: 'Forwarders' },
    has('dns', 'dns') && { to: '/p/dns/dns', icon: 'dns', label: 'DNS records' },
    has('apps', 'apps') && { to: '/p/apps/apps', icon: 'apps', label: 'Apps' },
    has('git', 'repos') && { to: '/p/git/repos', icon: 'download', label: 'Git deploy' },
    has('runtimes', 'apps') && { to: '/p/runtimes/apps', icon: 'terminal', label: 'Node.js & Python' },
    has('stats', 'visitors') && { to: '/p/stats/visitors', icon: 'dashboard', label: 'Visitors' },
    has('backups', 'backups') && { to: '/p/backups/backups', icon: 'archive', label: 'Backups' },
  ].filter(Boolean) as { to: string; icon: string; label: string }[],
)
</script>

<template>
  <div class="dh">
    <div class="dh-top">
      <div class="dh-id">
        <div class="dh-mark"><Icon name="globe" :size="26" /></div>
        <div>
          <div class="muted small"><router-link to="/domains">{{ $t('Domains') }}</router-link> /</div>
          <h1>{{ name }}</h1>
          <div v-if="dom" class="row small" style="gap: 6px">
            <span class="badge" :class="dom.kind === 'domain' ? 'brand' : ''">{{ $t(dom.kind) }}</span>
            <span v-if="dom.parent" class="muted">{{ $t('of {0}', [dom.parent]) }}</span>
            <span class="muted">· {{ $t('added {0}', [date(dom.created_at)]) }}</span>
          </div>
        </div>
      </div>
      <div class="row">
        <a class="btn" :href="`${scheme}://${name}/`" target="_blank" rel="noopener"><Icon name="globe" />{{ $t('Open the site') }}</a>
        <router-link v-if="isUser && session.user?.system_user && !session.features_off?.includes('files')" class="btn primary" :to="`/files?path=${encodeURIComponent(`sites/${name}/public`)}`"><Icon name="folder" />{{ $t('Website files') }}</router-link>
      </div>
    </div>

    <div v-if="!dom && !loading" class="note warn">{{ $t('This domain was not found.') }}</div>
    <div v-else-if="dom && !isUser" class="note">{{ $t('This domain belongs to {0}. Use "Log in as" on the account to manage its website, email and DNS.', [dom.owner]) }}</div>

    <template v-else-if="dom">
      <!-- status at a glance -->
      <div class="dh-stats">
        <div v-if="has('ssl', 'certs')" class="dh-stat">
          <span class="dh-dot" :class="sslTone" />
          <div><div class="muted small">HTTPS</div><b>{{ ssl?.status === 'Active' ? $t('Secure') : $t(ssl?.status || 'None') }}</b>
            <div v-if="ssl?.expires" class="muted small">{{ $t('until {0}', [ssl.expires]) }}</div></div>
        </div>
        <div class="dh-stat">
          <span class="dh-dot ok" />
          <div><div class="muted small">{{ $t('Website') }}</div><b>{{ $t(runs) }}</b>
            <div v-if="php" class="muted small">{{ php.version }}</div></div>
        </div>
        <div v-if="has('mail', 'mailboxes')" class="dh-stat">
          <span class="dh-dot" :class="mail.length ? 'ok' : ''" />
          <div><div class="muted small">{{ $t('Email') }}</div><b>{{ $t('{0} account(s)', [mail.length]) }}</b></div>
        </div>
        <div v-if="visits" class="dh-stat">
          <span class="dh-dot ok" />
          <div><div class="muted small">{{ $t('Visitors (30 days)') }}</div><b>{{ visits.month }}</b>
            <div class="muted small">{{ $t('{0} today', [visits.today]) }}</div></div>
        </div>
      </div>

      <!-- tools -->
      <div class="dh-tools">
        <router-link v-for="t in tools" :key="t.to" :to="t.to" class="dh-tool">
          <span class="dh-tool-icon"><Icon :name="t.icon" :size="20" /></span>
          <span>{{ $t(t.label) }}</span>
        </router-link>
      </div>

      <!-- details -->
      <div class="grid g2 dh-cards">
        <div v-if="has('ssl', 'certs')" class="card">
          <div class="spread"><h2><Icon name="lock" /> {{ $t('SSL certificate') }}</h2>
            <span class="badge" :class="{ ok: ssl?.status === 'Active', bad: ssl?.status === 'Expired', warn: ssl && ssl.status !== 'Active' && ssl.status !== 'Expired' }">{{ $t(ssl?.status || 'None') }}</span></div>
          <p v-if="ssl?.status === 'Active'" class="muted">{{ $t('Valid until {0}. It renews by itself.', [ssl.expires]) }}<br><span class="small">{{ ssl.names }}</span></p>
          <p v-else class="muted">{{ $t('Visitors get a warning without one. It is free and renews by itself.') }}</p>
          <button class="btn sm" :disabled="busy" @click="getCert"><span v-if="busy" class="spin" /><Icon v-else name="refresh" :size="15" />{{ $t(ssl?.status === 'Active' ? 'Renew now' : 'Get a certificate') }}</button>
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
            </div>
          </template>
        </div>

        <div v-if="has('mail', 'mailboxes')" class="card">
          <div class="spread"><h2><Icon name="mail" /> {{ $t('Email') }}</h2><router-link class="btn sm" to="/p/mail/mailboxes"><Icon name="plus" :size="15" />{{ $t('New email account') }}</router-link></div>
          <table v-if="mail.length"><tbody>
            <tr v-for="m in mail" :key="m.id"><td><Icon name="mail" :size="15" class="muted" /> {{ m.address }}</td><td class="muted small" style="text-align: right">{{ m.used }} / {{ m.quota }}</td></tr>
          </tbody></table>
          <p v-else class="muted">{{ $t('No email account on this domain yet.') }}</p>
        </div>

        <div v-if="has('dns', 'dns')" class="card">
          <div class="spread"><h2><Icon name="dns" /> {{ $t('DNS records') }}</h2><router-link class="btn sm" to="/p/dns/dns">{{ $t('Edit records') }}</router-link></div>
          <table v-if="dns.length"><tbody>
            <tr v-for="r in dns.slice(0, 8)" :key="r.id"><td style="width: 4rem"><span class="badge">{{ r.type }}</span></td><td class="small">{{ r.name }}</td><td class="mono small long">{{ r.content }}</td></tr>
          </tbody></table>
          <p v-else class="muted">{{ $t('No DNS record here for this name.') }}</p>
          <p v-if="dns.length > 8" class="muted small">{{ $t('and {0} more', [dns.length - 8]) }}</p>
        </div>
      </div>
    </template>
  </div>
</template>
