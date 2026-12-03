<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import FeatureIcon from '../components/FeatureIcon.vue'
import { lookFor } from '../look'
import { t } from '../i18n'
import { session, get, post, attempt, copy, toast, date, confirmAction, loadSession } from '../api'

// One domain and everything about it, like DirectAdmin's domain view: its status at a
// glance, every tool that applies to it, then its certificate, apps, email and DNS.
const route = useRoute()
const router = useRouter()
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
const canLoginAs = computed(() => session.user?.role !== 'reseller' || session.policies?.reseller_login_as !== false)
const isUser = computed(() => session.user?.role === 'user')
// Expiring still serves HTTPS and renews by itself: it counts as secure.
const secure = computed(() => ssl.value?.status === 'Active' || ssl.value?.status === 'Expiring')
const scheme = computed(() => (secure.value ? 'https' : 'http'))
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
    // Node.js and Python apps (one page each; older versions had one page for both).
    Promise.all(['node', 'python', 'apps'].map((k) => (has('runtimes', k) ? quiet(get(`/pages/runtimes/${k}`)) : null))).then((l) => l.flatMap((x) => x || [])),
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

// Connection check: where the name points, its name servers, why HTTPS waits.
const conn = ref<any>(null)
const checking = ref(false)
async function check() {
  if (!dom.value) return
  checking.value = true
  try { conn.value = await get(`/domains/${dom.value.id}/check`) } catch (e: any) { toast(e.message, 'error') }
  checking.value = false
}
watch(() => dom.value?.id, (id) => { conn.value = null; if (id && isUser.value) check() })
const here = computed(() => conn.value?.a_here === true)
const httpsLine = computed(() => {
  if (secure.value) return { tone: 'ok', text: t('HTTPS: issued') }
  const err = ssl.value?.error || ssl.value?.last_error
  if (err) return { tone: 'bad', text: t('HTTPS: failed: {0}', [err]) }
  if (conn.value && !here.value) return { tone: 'warn', text: t('HTTPS: waiting for DNS') }
  return { tone: 'warn', text: t('HTTPS: not issued yet, use Get a certificate') }
})
// A DNS name as the zone shows it: @ for the domain itself, www for www.<domain>.
const relName = (n: string) => (n === name.value ? '@' : n.endsWith('.' + name.value) ? n.slice(0, -name.value.length - 1) : n)
async function loginAs() {
  const o = dom.value.owner
  if (!(await confirmAction('Log in as', t("Open {0}'s panel? You act as this account (it is recorded in Activity) until you go back.", [o]), 'Log in as'))) return
  if (await attempt(() => post(`/accounts/${dom.value.user_id}/login-as`))) {
    await loadSession()
    router.push(`/domains/${name.value}`)
  }
}


async function getCert() {
  if (!(await confirmAction(secure.value ? 'Renew certificate' : 'Get a certificate', t("Ask Let's Encrypt for a certificate for {0}? It must point to this server. Let's Encrypt limits how often a name can be renewed, so do it only when needed: it also renews by itself.", [name.value]), secure.value ? 'Renew' : 'Get it'))) return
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
  if (!(await confirmAction('Pull now', t("Update {0} from its Git repository? Files you changed by hand in that folder are replaced by the repository's.", [name.value]), 'Pull'))) return
  if (await attempt(() => post(`/pages/git/repos/${encodeURIComponent(name.value)}/pull`, { inputs: {} }), 'Updated')) load()
}

// The website: what runs on it, in one line.
const runs = computed(() =>
  app.value ? `${app.value.app} ${app.value.version || ''}`.trim() : run.value ? run.value.runtime : git.value ? 'Git deploy' : 'Your own files',
)
const sslTone = computed(() => (ssl.value?.status === 'Active' ? 'ok' : ssl.value?.status === 'Expired' ? 'bad' : 'warn'))

// Addon pages keep this domain as their context.
const toolTo = (to: string) => (to.startsWith('/p/') ? `${to}?domain=${encodeURIComponent(name.value)}` : to)

// Every tool that applies to a domain, when the account has it.
const tools = computed(() =>
  [
    session.user?.system_user && !session.features_off?.includes('files') && { to: `/files?path=${encodeURIComponent(`sites/${name.value}/public`)}`, key: '/files', label: 'Website files' },
    has('php', 'versions') && { to: '/p/php/versions', key: 'php/versions', label: 'PHP version' },
    has('ssl', 'certs') && { to: '/p/ssl/certs', key: 'ssl/certs', label: 'SSL certificate' },
    has('nginx', 'redirects') && { to: '/p/nginx/redirects', key: 'nginx/redirects', label: 'Redirects' },
    has('nginx', 'protected') && { to: '/p/nginx/protected', key: 'nginx/protected', label: 'Protected folders' },
    has('nginx', 'errorpages') && { to: '/p/nginx/errorpages', key: 'nginx/errorpages', label: 'Error pages' },
    has('mail', 'mailboxes') && { to: '/p/mail/mailboxes', key: 'mail/mailboxes', label: 'Email accounts' },
    has('mail', 'forwarders') && { to: '/p/mail/forwarders', key: 'mail/forwarders', label: 'Forwarders' },
    has('dns', 'dns') && { to: '/p/dns/dns', key: 'dns/dns', label: 'DNS records' },
    has('apps', 'apps') && { to: '/p/apps/apps', key: 'apps/apps', label: 'Apps' },
    has('git', 'repos') && { to: '/p/git/repos', key: 'git/repos', label: 'Git deploy' },
    has('runtimes', 'node') && { to: '/p/runtimes/node', key: 'runtimes/node', label: 'Node.js' },
    has('runtimes', 'python') && { to: '/p/runtimes/python', key: 'runtimes/python', label: 'Python' },
    has('runtimes', 'apps') && { to: '/p/runtimes/apps', key: 'runtimes/apps', label: 'Node.js & Python' },
    has('stats', 'visitors') && { to: '/p/stats/visitors', key: 'stats/visitors', label: 'Visitors' },
    has('backups', 'backups') && { to: '/p/backups/backups', key: 'backups/backups', label: 'Backups' },
  ].filter(Boolean) as { to: string; key: string; label: string }[],
)
</script>

<template>
  <div class="dh">
    <div class="dh-top">
      <div class="dh-id">
        <div class="dh-mark"><Icon name="globe" :size="28" /></div>
        <div class="dh-text">
          <div class="muted small"><router-link to="/domains">{{ $t('Domains') }}</router-link> /</div>
          <div class="dh-title">
            <h1 :title="name">{{ name }}</h1>
            <a class="btn ghost icon sm" :href="`${scheme}://${name}/`" target="_blank" rel="noopener" :title="$t('Open the site')" :aria-label="$t('Open the site')"><Icon name="external" :size="16" /></a>
            <button class="btn ghost icon sm" :title="$t('Copy')" :aria-label="$t('Copy')" @click="copy(name)"><Icon name="copy" :size="16" /></button>
          </div>
          <div v-if="dom" class="dh-meta small muted">
            <span class="dh-kind"><span class="dot" :class="dom.kind === 'domain' ? 'ok' : ''" />{{ $t(dom.kind) }}</span>
            <span v-if="dom.parent">{{ $t('of {0}', [dom.parent]) }}</span>
            <span>{{ $t('added {0}', [date(dom.created_at)]) }}</span>
          </div>
        </div>
      </div>
      <div class="row">
        <router-link v-if="isUser && session.user?.system_user && !session.features_off?.includes('files')" class="btn primary" :to="`/files?path=${encodeURIComponent(`sites/${name}/public`)}`"><Icon name="folder" />{{ $t('Website files') }}</router-link>
      </div>
    </div>

    <div v-if="!dom && !loading" class="note warn">{{ $t('This domain was not found.') }}</div>
    <template v-else-if="dom && !isUser">
    <div class="note">{{ $t('This domain belongs to {0}. Use "Log in as" on the account to manage its website, email and DNS.', [dom.owner]) }}</div>
    <div class="row mt-4">
      <router-link class="btn" :to="`/accounts/${dom.user_id}`"><Icon name="user" :size="15" />{{ $t('Open account {0}', [dom.owner]) }}</router-link>
      <button v-if="canLoginAs" class="btn" @click="loginAs"><Icon name="login" :size="15" />{{ $t('Log in as {0}', [dom.owner]) }}</button>
    </div>
    </template>

    <template v-else-if="dom">
      <!-- status at a glance -->
      <div class="dh-stats">
        <div v-if="has('ssl', 'certs')" class="dh-stat">
          <span class="dh-dot" :class="sslTone" />
          <div><div class="muted small">HTTPS</div><b>{{ secure ? $t('Secure') : $t(ssl?.status || 'None') }}</b>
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
        <router-link v-for="t in tools" :key="t.to" :to="toolTo(t.to)" class="dh-tool">
          <FeatureIcon :look="lookFor(t.key)" :size="30" />
          <span>{{ $t(t.label) }}</span>
        </router-link>
      </div>

      <!-- details -->
      <div class="grid g2 dh-cards">
        <div v-if="dom.kind !== 'alias'" class="card">
          <div class="spread"><h2><Icon name="dns" /> {{ $t('Connection') }}</h2>
            <button class="btn sm" :disabled="checking" @click="check"><span v-if="checking" class="spin" /><Icon v-else name="refresh" :size="15" />{{ $t('Check again') }}</button></div>
          <template v-if="conn">
            <p v-if="conn.lookup_failed" class="muted">{{ $t('The public DNS could not be reached. Try again in a moment.') }}</p>
            <template v-else>
              <div class="row gap-2 nowrap"><span class="dot" :class="here ? 'ok' : 'bad'" />{{ here ? $t('Points to this server') : conn.a.length ? $t('Points to {0} (not here)', [conn.a.join(', ')]) : $t('Does not point anywhere yet') }}</div>
              <div v-if="conn.www.length || here" class="row gap-2 nowrap"><span class="dot" :class="conn.www_here ? 'ok' : 'warn'" />{{ conn.www_here ? $t('www points to this server') : $t('www does not point to this server') }}</div>
              <div v-if="conn.aaaa.length" class="row gap-2 nowrap muted small"><span class="dot" />{{ $t('IPv6 (AAAA): {0}', [conn.aaaa.join(', ')]) }}</div>
              <div class="row gap-2 nowrap"><span class="dot" :class="conn.ns_here ? 'ok' : 'warn'" />{{ conn.ns_here ? $t('Name servers: ours ({0})', [conn.ns.join(', ')]) : conn.ns.length ? $t('Name servers: elsewhere ({0})', [conn.ns.join(', ')]) : $t('Name servers: not found') }}</div>
            </template>
            <div class="row gap-2 nowrap"><span class="dot" :class="httpsLine.tone" />{{ httpsLine.text }}</div>
            <template v-if="!conn.lookup_failed && !here">
              <p class="muted small">{{ $t('At your registrar, set either these name servers, or one A record.') }}</p>
              <div v-for="n in conn.ns_ours" :key="n" class="row gap-2"><code>{{ n }}</code><button class="btn sm icon ghost" :title="$t('Copy')" @click="copy(n)"><Icon name="copy" :size="14" /></button></div>
              <div v-if="conn.server_ip" class="row gap-2"><span class="muted small">A</span><code>{{ conn.server_ip }}</code><button class="btn sm icon ghost" :title="$t('Copy')" @click="copy(conn.server_ip)"><Icon name="copy" :size="14" /></button></div>
            </template>
          </template>
          <div v-else class="empty"><span class="spin" /></div>
        </div>

        <div v-if="has('ssl', 'certs')" class="card">
          <div class="spread"><h2><Icon name="lock" /> {{ $t('SSL certificate') }}</h2>
            <span class="badge" :class="{ ok: ssl?.status === 'Active', bad: ssl?.status === 'Expired', warn: ssl && ssl.status !== 'Active' && ssl.status !== 'Expired' }">{{ $t(ssl?.status || 'None') }}</span></div>
          <p v-if="secure" class="muted">{{ $t('Valid until {0}. It renews by itself.', [ssl.expires]) }}<br><span class="small trunc-line" :title="ssl.names">{{ ssl.names }}</span></p>
          <p v-else class="muted">{{ $t('Visitors get a warning without one. It is free and renews by itself.') }}</p>
          <button class="btn sm" :disabled="busy" @click="getCert"><span v-if="busy" class="spin" /><Icon v-else name="refresh" :size="15" />{{ $t(secure ? 'Renew now' : 'Get a certificate') }}</button>
        </div>

        <div class="card">
          <div class="spread"><h2><Icon name="apps" /> {{ $t('On this domain') }}</h2></div>
          <template v-if="app">
            <p><b>{{ app.app }} {{ app.version }}</b> <span class="muted">· {{ $t('database {0}', [app.database || '-']) }}</span></p>
            <router-link class="btn sm" :to="toolTo('/p/apps/apps')">{{ $t('Manage the app') }}</router-link>
          </template>
          <template v-else-if="run">
            <p><b>{{ run.runtime }}</b> · {{ run.folder }} · <span class="badge" :class="run.status === 'Running' ? 'ok' : 'warn'">{{ $t(run.status) }}</span></p>
            <router-link class="btn sm" :to="toolTo(has('runtimes', 'apps') ? '/p/runtimes/apps' : String(run.runtime).startsWith('Python') ? '/p/runtimes/python' : '/p/runtimes/node')">{{ $t('Manage the app') }}</router-link>
          </template>
          <template v-else-if="git">
            <p class="trunc-line" :title="git.url"><b>Git</b> · {{ git.url }} ({{ git.branch }})</p><p class="muted small trunc-line">{{ git.commit }}</p>
            <button class="btn sm" @click="pull">{{ $t('Pull now') }}</button>
          </template>
          <template v-else>
            <p class="muted">{{ $t('Your website files, served from sites/{0}/public.', [name]) }}</p>
            <div class="row">
              <router-link v-if="has('apps', 'apps')" class="btn sm" :to="toolTo('/p/apps/apps')">{{ $t('Install an app') }}</router-link>
              <router-link v-if="has('git', 'repos')" class="btn sm" :to="toolTo('/p/git/repos')">{{ $t('Deploy from Git') }}</router-link>
            </div>
          </template>
        </div>

        <div v-if="has('mail', 'mailboxes')" class="card">
          <div class="spread"><h2><Icon name="mail" /> {{ $t('Email') }}</h2><router-link class="btn sm" :to="toolTo('/p/mail/mailboxes')"><Icon name="plus" :size="15" />{{ $t('New email account') }}</router-link></div>
          <table v-if="mail.length"><tbody>
            <tr v-for="m in mail" :key="m.id"><td><Icon name="mail" :size="15" class="muted" /> {{ m.address }}</td><td class="muted small ta-r">{{ m.used }} / {{ m.quota }}</td></tr>
          </tbody></table>
          <p v-else class="muted">{{ $t('No email account on this domain yet.') }}</p>
        </div>

        <div v-if="has('dns', 'dns')" class="card">
          <div class="spread"><h2><Icon name="dns" /> {{ $t('DNS records') }}</h2><router-link class="btn sm" :to="toolTo('/p/dns/dns')">{{ $t('Edit records') }}</router-link></div>
          <table v-if="dns.length"><tbody>
            <tr v-for="r in dns.slice(0, 8)" :key="r.id"><td style="width: 4rem"><span class="badge">{{ r.type }}</span></td><td class="small">{{ relName(r.name) }}</td><td class="mono small trunc" :title="r.content">{{ r.content }}</td><td class="ta-r"><button class="btn sm icon ghost" :title="$t('Copy')" :aria-label="$t('Copy')" @click="copy(r.content)"><Icon name="copy" :size="14" /></button></td></tr>
          </tbody></table>
          <p v-else class="muted">{{ $t('No DNS record here for this name.') }}</p>
          <p v-if="dns.length > 8" class="muted small">{{ $t('and {0} more', [dns.length - 8]) }}</p>
        </div>
      </div>
    </template>
  </div>
</template>
