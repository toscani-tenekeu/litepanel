<script setup lang="ts">
import Icon from '../components/Icon.vue'
import { onMounted, onBeforeUnmount, ref } from 'vue'
import Meter from '../components/Meter.vue'
import { session, get, bytes, mb, limit, duration } from '../api'

const ov = ref<any>(null)
const s = ref<any>(null)
let es: EventSource | null = null

onMounted(async () => {
  ov.value = await get('/overview')
  if (session.user?.role === 'admin') {
    es = new EventSource('/api/stats/stream')
    es.onmessage = (e) => (s.value = JSON.parse(e.data))
  }
})
onBeforeUnmount(() => es?.close())

const pct = (a: number, b: number) => (b ? Math.round((a / b) * 100) : 0)
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Dashboard') }}</h1><p>{{ $t('Welcome back, {0}.', [session.user?.username]) }}</p></div>
  </div>

  <div v-if="session.user?.role === 'admin'" class="stack">
    <div class="grid g4">
      <div class="card stat">
        <div class="label">{{ $t('CPU') }}<Icon name="services" :size="18" /></div>
        <div class="value">{{ s ? s.cpu.toFixed(1) : '-' }}%</div>
        <div class="sub">{{ $t('Load {0}', [s ? s.load.map((x: number) => x.toFixed(2)).join(' ') : '-']) }}</div>
        <Meter :used="s?.cpu || 0" :total="100" />
      </div>
      <div class="card stat">
        <div class="label">{{ $t('Memory') }}<Icon name="server" :size="18" /></div>
        <div class="value">{{ s ? pct(s.mem_used, s.mem_total) : '-' }}%</div>
        <div class="sub">{{ s ? $t('{0} of {1}', [bytes(s.mem_used), bytes(s.mem_total)]) : '-' }}</div>
        <Meter :used="s?.mem_used || 0" :total="s?.mem_total || 0" />
      </div>
      <div class="card stat">
        <div class="label">{{ $t('Disk (/)') }}<Icon name="database" :size="18" /></div>
        <div class="value">{{ s ? pct(s.disk_used, s.disk_total) : '-' }}%</div>
        <div class="sub">{{ s ? $t('{0} of {1}', [bytes(s.disk_used), bytes(s.disk_total)]) : '-' }}</div>
        <Meter :used="s?.disk_used || 0" :total="s?.disk_total || 0" />
      </div>
      <div class="card stat">
        <div class="label">{{ $t('Network') }}<Icon name="globe" :size="18" /></div>
        <div class="value" style="font-size: 1.5rem">
          {{ $t('{0}/s in', [s ? bytes(s.rx_rate) : '-']) }}
        </div>
        <div class="sub">{{ s ? $t('{0}/s out', [bytes(s.tx_rate)]) : '-' }}</div>
      </div>
    </div>
    <div class="grid g2" v-if="ov">
      <div class="card">
        <h2>{{ $t('Server') }}</h2>
        <table>
          <tbody>
            <tr><td class="muted">{{ $t('Hostname') }}</td><td>{{ ov.host.hostname }}</td></tr>
            <tr><td class="muted">{{ $t('System') }}</td><td>{{ ov.host.os }}</td></tr>
            <tr><td class="muted">{{ $t('Kernel') }}</td><td>{{ ov.host.kernel }}</td></tr>
            <tr><td class="muted">{{ $t('CPU') }}</td><td>{{ ov.host.cpus }} × {{ ov.host.cpu_model || $t('CPU') }}</td></tr>
            <tr><td class="muted">{{ $t('Uptime') }}</td><td>{{ s ? duration(s.uptime) : '-' }}</td></tr>
            <tr><td class="muted">{{ $t('Swap') }}</td><td>{{ s ? $t('{0} of {1}', [bytes(s.swap_used), bytes(s.swap_total)]) : '-' }}</td></tr>
          </tbody>
        </table>
      </div>
      <div class="card">
        <h2>{{ $t('Accounts') }}</h2>
        <div class="grid gs">
          <div class="stat"><div class="label">{{ $t('Users') }}</div><div class="value">{{ ov.users }}</div></div>
          <div class="stat"><div class="label">{{ $t('Resellers') }}</div><div class="value">{{ ov.resellers }}</div></div>
          <div class="stat"><div class="label">{{ $t('Admins') }}</div><div class="value">{{ ov.admins }}</div></div>
          <div class="stat"><div class="label">{{ $t('Domains') }}</div><div class="value">{{ ov.domains }}</div></div>
          <div class="stat"><div class="label">{{ $t('Packages') }}</div><div class="value">{{ ov.packages }}</div></div>
          <div class="stat"><div class="label">{{ $t('Suspended') }}</div><div class="value">{{ ov.suspended }}</div></div>
        </div>
        <div class="row" style="margin-top: 16px">
          <router-link class="btn" to="/accounts">{{ $t('Manage accounts') }}</router-link>
          <router-link v-if="session.file_tools?.includes('panel:services')" class="btn" to="/services">{{ $t('Services') }}</router-link>
        </div>
      </div>
    </div>
  </div>

  <div v-else-if="session.user?.role === 'reseller' && ov" class="stack">
    <div class="grid g4">
      <div class="card stat">
        <div class="label">{{ $t('Accounts') }}</div>
        <div class="value">{{ ov.users }}</div>
        <div class="sub">{{ $t('of {0}', [limit(ov.package?.max_users)]) }}</div>
        <Meter v-if="ov.package?.max_users" :used="ov.users" :total="ov.package.max_users" />
      </div>
      <div class="card stat">
        <div class="label">{{ $t('Disk given out') }}</div>
        <div class="value">{{ mb(ov.allocated.disk_mb) }}</div>
        <div class="sub">{{ $t('of {0}', [mb(ov.package?.disk_mb)]) }}</div>
        <Meter v-if="ov.package?.disk_mb" :used="ov.allocated.disk_mb" :total="ov.package.disk_mb" />
      </div>
      <div class="card stat">
        <div class="label">{{ $t('Bandwidth given out') }}</div>
        <div class="value">{{ mb(ov.allocated.bandwidth_mb) }}</div>
        <div class="sub">{{ $t('of {0}', [mb(ov.package?.bandwidth_mb)]) }}</div>
        <Meter v-if="ov.package?.bandwidth_mb" :used="ov.allocated.bandwidth_mb" :total="ov.package.bandwidth_mb" />
      </div>
      <div class="card stat">
        <div class="label">{{ $t('Domains') }}</div>
        <div class="value">{{ ov.domains }}</div>
        <div class="sub">{{ $t('{0} given out of {1}', [ov.allocated.domains, limit(ov.package?.domains)]) }}</div>
      </div>
    </div>
    <div class="row">
      <router-link class="btn primary" to="/accounts">{{ $t('Manage accounts') }}</router-link>
      <router-link class="btn" to="/packages">{{ $t('Packages') }}</router-link>
    </div>
  </div>

  <div v-else-if="ov" class="stack">
    <div class="grid g4">
      <div class="card stat">
        <div class="label">{{ $t('Domains') }}</div>
        <div class="value">{{ ov.domains }}</div>
        <div class="sub">{{ $t('of {0}', [limit(ov.package?.domains)]) }}</div>
        <Meter v-if="ov.package?.domains" :used="ov.domains" :total="ov.package.domains" />
      </div>
      <div class="card stat">
        <div class="label">{{ $t('Subdomains') }}</div>
        <div class="value">{{ ov.subdomains }}</div>
        <div class="sub">{{ $t('of {0}', [limit(ov.package?.subdomains)]) }}</div>
        <Meter v-if="ov.package?.subdomains" :used="ov.subdomains" :total="ov.package.subdomains" />
      </div>
      <div class="card stat">
        <div class="label">{{ $t('Aliases') }}</div>
        <div class="value">{{ ov.aliases }}</div>
        <div class="sub">{{ $t('of {0}', [limit(ov.package?.aliases)]) }}</div>
      </div>
      <div class="card stat">
        <div class="label">{{ $t('Package') }}</div>
        <div class="value" style="font-size: 18px; margin-top: 6px">{{ ov.package?.name || $t('None') }}</div>
      </div>
    </div>
    <div class="card" v-if="ov.package">
      <h2>{{ $t('Your limits') }}</h2>
      <div class="grid gs">
        <div class="stat"><div class="label">{{ $t('Disk') }}</div><div class="value" style="font-size: 17px">{{ mb(ov.package.disk_mb) }}</div></div>
        <div class="stat"><div class="label">{{ $t('Bandwidth') }}</div><div class="value" style="font-size: 17px">{{ mb(ov.package.bandwidth_mb) }}</div></div>
        <div class="stat"><div class="label">{{ $t('CPU') }}</div><div class="value" style="font-size: 17px">{{ ov.package.cpu_pct ? ov.package.cpu_pct + '%' : $t('Unlimited') }}</div></div>
        <div class="stat"><div class="label">{{ $t('Memory') }}</div><div class="value" style="font-size: 17px">{{ mb(ov.package.ram_mb) }}</div></div>
      </div>
    </div>
    <router-link class="btn primary" to="/domains">{{ $t('Manage domains') }}</router-link>
  </div>
</template>
