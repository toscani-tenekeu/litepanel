<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import Icon from '../components/Icon.vue'
import BrandIcon from '../components/BrandIcon.vue'
import { logoFor } from '../logos'
import Meter from '../components/Meter.vue'
import Overview from '../components/layout/Overview.vue'
import ToolGroups from '../components/layout/ToolGroups.vue'
import { session, get, bytes, mb, limit, duration, copy } from '../api'
import { navGroups } from '../nav'
import { brand } from '../brand'
import { tasks } from '../tasks'
import { t } from '../i18n'

// The home of each role: what matters about the account or the server on the left,
// every tool in groups on the right.
const ov = ref<any>(null)
const s = ref<any>(null)
const panel = ref<any>(null)
let es: EventSource | null = null
const role = computed(() => session.user?.role)
const pkg = computed(() => ov.value?.package || null)

onMounted(async () => {
  ov.value = await get('/overview')
  if (role.value === 'admin') {
    es = new EventSource('/api/stats/stream')
    es.onmessage = (e) => (s.value = JSON.parse(e.data))
    get('/panel/version').then((v) => (panel.value = v)).catch(() => {})
    loadAttention()
  }
})
onBeforeUnmount(() => es?.close())

// Needs attention (admin): what is wrong, from the APIs the other pages already use.
type Item = { tone: 'bad' | 'warn'; text: string; to: string }
const att = ref<Item[] | null>(null)
const quiet = <T,>(p: Promise<T>) => p.catch(() => null as T)
async function loadAttention() {
  const [svc, tk, up, certs] = await Promise.all([quiet(get('/services')), quiet(get('/tasks')), quiet(get('/updates')), quiet(get('/pages/ssl/certs'))])
  const l: Item[] = []
  const failed = (Array.isArray(svc) ? svc : []).filter((x: any) => x.active === 'failed').length
  if (failed) l.push({ tone: 'bad', text: t(failed > 1 ? '{0} services failed' : '{0} service failed', [failed]), to: '/services?filter=failed' })
  const day = Date.now() / 1000 - 86400
  const bad = (Array.isArray(tk) ? tk : []).filter((x: any) => x.status === 'failed' && (x.finished_at || x.created_at) > day).length
  if (bad) l.push({ tone: 'bad', text: t(bad > 1 ? '{0} tasks failed in the last 24 hours' : '{0} task failed in the last 24 hours', [bad]), to: '/tasks' })
  const pk = up?.packages?.length || 0
  if (pk) l.push({ tone: 'warn', text: t(pk > 1 ? '{0} system updates waiting' : '{0} system update waiting', [pk]), to: '/updates' })
  const cs = (Array.isArray(certs) ? certs : []).filter((x: any) => x.status === 'Expired' || x.status === 'Expiring')
  if (cs.length) l.push({ tone: cs.some((x: any) => x.status === 'Expired') ? 'bad' : 'warn', text: t(cs.length > 1 ? '{0} certificates expiring or expired' : '{0} certificate expiring or expired', [cs.length]), to: '/domains' })
  att.value = l
}
const diskHigh = computed(() => (s.value?.disk_total ? pct(s.value.disk_used, s.value.disk_total) : 0))
const attention = computed<Item[]>(() => {
  if (!att.value) return []
  const l = [...att.value]
  if (diskHigh.value > 85) l.push({ tone: diskHigh.value > 95 ? 'bad' : 'warn', text: t('Disk is {0}% full', [diskHigh.value]), to: '/files' })
  if (panel.value?.newer) l.push({ tone: 'warn', text: t('litePanel {0} is available', [panel.value.latest]), to: '/updates' })
  return l
})

const pct = (a: number, b: number) => (b ? Math.round((a / b) * 100) : 0)
// The tools: every group of the menu but the home itself.
const groups = computed(() => navGroups.value.filter((g) => g.title))
const status = computed<Record<string, string>>(() => {
  const o = ov.value
  if (!o) return {}
  if (role.value === 'admin') return { '/accounts': t('{0} accounts', [o.users + o.resellers + o.admins]), '/domains': t('{0} domains', [o.domains]), '/packages': t('{0} packages', [o.packages]) }
  if (role.value === 'reseller') return { '/accounts': t('{0} accounts', [o.users]), '/domains': t('{0} domains', [o.domains]), '/packages': t('{0} packages', [o.packages]) }
  return { '/domains': t('{0} domains', [o.domains]) }
})
// The running distribution's logo (os-release ID; Rocky's ID is "rocky", RHEL's "rhel").
const osLogo = computed(() => {
  const id = String(ov.value?.host?.os_id || '').toLowerCase()
  const name = ({ rocky: 'rockylinux', rhel: 'redhat', 'opensuse-leap': 'opensuse', 'opensuse-tumbleweed': 'opensuse', arch: 'archlinux' } as Record<string, string>)[id] || id
  return name && logoFor(name) ? name : ''
})
const initials = computed(() => (session.user?.username || '?').slice(0, 2).toUpperCase())
const lim = (n: number) => (n > 0 ? n : 0)
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Welcome back, {0}', [session.user?.username]) }}</h1>
      <p>{{ role === 'admin' ? $t('Your server at a glance, and every tool.') : role === 'reseller' ? $t('Your accounts at a glance, and every tool.') : $t('Your account at a glance, and every tool.') }}</p></div>
  </div>

  <Overview v-if="ov">
    <template #rail>
      <!-- hosting account -->
      <template v-if="role === 'user'">
        <div class="rail-sec">
          <div class="rail-id"><span class="rail-avatar">{{ initials }}</span><div><b>{{ session.user?.username }}</b><span class="muted small">{{ pkg ? $t('Package {0}', [pkg.name]) : $t('No package') }}</span></div></div>
          <router-link v-if="ov.main_domain" :to="`/domains/${ov.main_domain}`" class="rail-row c-inherit"><span>{{ $t('Main domain') }}</span><span>{{ ov.main_domain }}</span></router-link>
        </div>
        <div class="rail-sec">
          <h3>{{ $t('Usage') }}</h3>
          <div v-if="ov.usage" class="rail-meter">
            <div class="spread"><span>{{ $t('Disk') }}</span><span>{{ ov.usage.disk_mb ? mb(ov.usage.disk_mb) : '0 MB' }} / {{ pkg?.disk_mb ? mb(pkg.disk_mb) : $t('Unlimited') }}</span></div>
            <Meter :used="ov.usage.disk_mb" :total="lim(pkg?.disk_mb || 0)" />
          </div>
          <div v-if="ov.usage && ov.usage.bandwidth_mb != null" class="rail-meter">
            <div class="spread"><span>{{ $t('Bandwidth this month') }}</span><span>{{ mb(ov.usage.bandwidth_mb) }} / {{ pkg?.bandwidth_mb ? mb(pkg.bandwidth_mb) : $t('Unlimited') }}</span></div>
            <Meter :used="ov.usage.bandwidth_mb" :total="lim(pkg?.bandwidth_mb || 0)" />
          </div>
          <div v-if="ov.usage && pkg?.inodes" class="rail-meter">
            <div class="spread"><span>{{ $t('Files') }}</span><span>{{ ov.usage.inodes.toLocaleString() }} / {{ pkg.inodes.toLocaleString() }}</span></div>
            <Meter :used="ov.usage.inodes" :total="pkg.inodes" />
          </div>
          <div class="rail-meter">
            <div class="spread"><span>{{ $t('Domains') }}</span><span>{{ ov.domains }} / {{ limit(pkg?.domains || 0) }}</span></div>
            <Meter :used="ov.domains" :total="lim(pkg?.domains || 0)" />
          </div>
          <div class="rail-meter">
            <div class="spread"><span>{{ $t('Subdomains') }}</span><span>{{ ov.subdomains }} / {{ limit(pkg?.subdomains || 0) }}</span></div>
            <Meter :used="ov.subdomains" :total="lim(pkg?.subdomains || 0)" />
          </div>
          <div class="rail-row"><span>{{ $t('Domain aliases') }}</span><span>{{ ov.aliases }} / {{ limit(pkg?.aliases || 0) }}</span></div>
        </div>
        <div class="rail-sec">
          <h3>{{ $t('Server') }}</h3>
          <div class="rail-row"><span>{{ $t('IP address') }}</span><span>{{ ov.ip || '-' }}<button v-if="ov.ip" class="btn sm icon ghost copy-btn" :title="$t('Copy')" :aria-label="$t('Copy')" @click="copy(ov.ip)"><Icon name="copy" :size="14" /></button></span></div>
          <div class="rail-row"><span>{{ $t('Server name') }}</span><span>{{ ov.hostname }}</span></div>
          <div class="rail-row"><span>{{ $t('Name servers') }}</span><span>{{ ov.nameservers?.length ? ov.nameservers.join(', ') : ov.hostname }}<button class="btn sm icon ghost copy-btn" :title="$t('Copy')" :aria-label="$t('Copy')" @click="copy(ov.nameservers?.length ? ov.nameservers.join('\n') : ov.hostname)"><Icon name="copy" :size="14" /></button></span></div>
        </div>
      </template>

      <!-- reseller -->
      <template v-else-if="role === 'reseller'">
        <div class="rail-sec">
          <div class="rail-id"><span class="rail-avatar">{{ initials }}</span><div><b>{{ brand.name || session.user?.username }}</b><span class="muted small">{{ pkg ? $t('Reseller package {0}', [pkg.name]) : $t('Reseller') }}</span></div></div>
        </div>
        <div class="rail-sec">
          <h3>{{ $t('Your allocation') }}</h3>
          <div class="rail-meter">
            <div class="spread"><span>{{ $t('Accounts') }}</span><span>{{ ov.users }} / {{ limit(pkg?.max_users || 0) }}</span></div>
            <Meter :used="ov.users" :total="lim(pkg?.max_users || 0)" />
          </div>
          <div class="rail-meter">
            <div class="spread"><span>{{ $t('Disk given out') }}</span><span>{{ ov.allocated.disk_mb ? mb(ov.allocated.disk_mb) : '0 MB' }} / {{ pkg?.disk_mb ? mb(pkg.disk_mb) : $t('Unlimited') }}</span></div>
            <Meter :used="ov.allocated.disk_mb" :total="lim(pkg?.disk_mb || 0)" />
          </div>
          <div class="rail-meter">
            <div class="spread"><span>{{ $t('Bandwidth given out') }}</span><span>{{ ov.allocated.bandwidth_mb ? mb(ov.allocated.bandwidth_mb) : '0 MB' }} / {{ pkg?.bandwidth_mb ? mb(pkg.bandwidth_mb) : $t('Unlimited') }}</span></div>
            <Meter :used="ov.allocated.bandwidth_mb" :total="lim(pkg?.bandwidth_mb || 0)" />
          </div>
          <div class="rail-row"><span>{{ $t('Domains') }}</span><span>{{ ov.domains }}</span></div>
          <div class="rail-row"><span>{{ $t('Suspended') }}</span><span>{{ ov.suspended }}</span></div>
        </div>
        <div class="rail-sec">
          <h3>{{ $t('Server') }}</h3>
          <div class="rail-row"><span>{{ $t('IP address') }}</span><span>{{ ov.ip || '-' }}<button v-if="ov.ip" class="btn sm icon ghost copy-btn" :title="$t('Copy')" :aria-label="$t('Copy')" @click="copy(ov.ip)"><Icon name="copy" :size="14" /></button></span></div>
          <div class="rail-row"><span>{{ $t('Server name') }}</span><span>{{ ov.hostname }}</span></div>
        </div>
      </template>

      <!-- admin -->
      <template v-else>
        <div class="rail-sec">
          <div class="rail-id"><span v-if="osLogo" class="rail-avatar os" :title="ov.host?.os"><BrandIcon :name="osLogo" :size="40" /></span><span v-else class="rail-avatar"><Icon name="server" :size="20" /></span><div><b>{{ ov.host?.hostname }}</b><span class="muted small">{{ ov.host?.os }}</span></div></div>
          <div class="rail-row"><span>{{ $t('IP address') }}</span><span>{{ ov.ip || '-' }}<button v-if="ov.ip" class="btn sm icon ghost copy-btn" :title="$t('Copy')" :aria-label="$t('Copy')" @click="copy(ov.ip)"><Icon name="copy" :size="14" /></button></span></div>
          <div class="rail-row"><span>{{ $t('Kernel') }}</span><span>{{ ov.host?.kernel }}</span></div>
          <div class="rail-row"><span>{{ $t('Uptime') }}</span><span>{{ s ? duration(s.uptime) : '-' }}</span></div>
          <div class="rail-row"><span>CPU</span><span>{{ ov.host?.cpus }} × {{ (ov.host?.cpu_model || '').replace(/\(.*?\)/g, '').trim() }}</span></div>
        </div>
        <div class="rail-sec">
          <h3>{{ $t('Usage') }}</h3>
          <div class="rail-meter"><div class="spread"><span>CPU</span><span>{{ s ? s.cpu.toFixed(1) + '%' : '-' }}</span></div><Meter :used="s?.cpu || 0" :total="100" /></div>
          <div class="rail-meter"><div class="spread"><span>{{ $t('Memory') }}</span><span>{{ s ? `${bytes(s.mem_used)} / ${bytes(s.mem_total)}` : '-' }}</span></div><Meter :used="s?.mem_used || 0" :total="s?.mem_total || 0" /></div>
          <div class="rail-meter"><div class="spread"><span>{{ $t('Disk') }}</span><span>{{ s ? `${bytes(s.disk_used)} / ${bytes(s.disk_total)}` : '-' }}</span></div><Meter :used="s?.disk_used || 0" :total="s?.disk_total || 0" /></div>
          <div class="rail-row"><span>{{ $t('Load') }}</span><span>{{ s ? s.load.map((x: number) => x.toFixed(2)).join(' ') : '-' }}</span></div>
          <div class="rail-row"><span>{{ $t('Network') }}</span><span>{{ s ? `↓ ${bytes(s.rx_rate)}/s · ↑ ${bytes(s.tx_rate)}/s` : '-' }}</span></div>
        </div>
        <div class="rail-sec">
          <h3>litePanel</h3>
          <div class="rail-row"><span>{{ $t('Version') }}</span><span>{{ session.version }}</span></div>
          <router-link v-if="panel?.newer" to="/updates" class="rail-row c-inherit"><span>{{ $t('Update') }}</span><span class="badge brand">{{ panel.latest }}</span></router-link>
          <router-link to="/tasks" class="rail-row c-inherit"><span>{{ $t('Running tasks') }}</span><span>{{ tasks.running.length }}</span></router-link>
        </div>
      </template>
    </template>

    <div v-if="attention.length" class="card attention">
      <h2>{{ $t('Needs attention') }}</h2>
      <router-link v-for="a in attention" :key="a.text" :to="a.to" class="rail-row c-inherit"><span class="row gap-2 nowrap"><span class="dot" :class="a.tone" />{{ a.text }}</span><Icon name="chevron" :size="14" /></router-link>
    </div>
    <div v-if="role === 'admin'" class="ov-strip">
      <router-link to="/accounts?tab=user" class="c-inherit"><b>{{ ov.users }}</b><span>{{ $t('Hosting accounts') }}</span></router-link>
      <router-link to="/accounts?tab=reseller" class="c-inherit"><b>{{ ov.resellers }}</b><span>{{ $t('Resellers') }}</span></router-link>
      <router-link to="/domains" class="c-inherit"><b>{{ ov.domains }}</b><span>{{ $t('Domains') }}</span></router-link>
      <router-link to="/packages" class="c-inherit"><b>{{ ov.packages }}</b><span>{{ $t('Packages') }}</span></router-link>
      <router-link to="/accounts?tab=suspended" class="c-inherit"><b>{{ ov.suspended }}</b><span>{{ $t('Suspended') }}</span></router-link>
    </div>
    <div v-else-if="role === 'reseller'" class="ov-strip">
      <router-link to="/accounts" class="c-inherit"><b>{{ ov.users }}</b><span>{{ $t('Accounts') }}</span></router-link>
      <router-link to="/domains" class="c-inherit"><b>{{ ov.domains }}</b><span>{{ $t('Domains') }}</span></router-link>
      <router-link to="/packages" class="c-inherit"><b>{{ ov.packages }}</b><span>{{ $t('Packages') }}</span></router-link>
      <router-link to="/accounts?tab=suspended" class="c-inherit"><b>{{ ov.suspended }}</b><span>{{ $t('Suspended') }}</span></router-link>
    </div>
    <ToolGroups :groups="groups" :status="status" />
  </Overview>
  <div v-else class="empty"><span class="spin" /></div>
</template>
