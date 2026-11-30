<script setup lang="ts">
import { onMounted, ref } from 'vue'
import Icon from '../components/Icon.vue'
import { get, put, attempt, confirmAction } from '../api'

const st = ref<any>(null)
const enabled = ref(false)
const tcp = ref<number[]>([])
const udp = ref<number[]>([])
const blocked = ref<{ value: string; note: string }[]>([])
const newTcp = ref('')
const newUdp = ref('')
const newIp = ref('')
const newNote = ref('')
const busy = ref(false)
const common = [[80, 'HTTP'], [443, 'HTTPS'], [21, 'FTP'], [25, 'SMTP'], [587, 'Submission'], [993, 'IMAPS'], [53, 'DNS']] as const

async function load() {
  const r = await get('/firewall')
  st.value = r.status
  enabled.value = r.enabled
  tcp.value = r.tcp
  udp.value = r.udp
  blocked.value = r.blocked
}
onMounted(load)

function addPort(list: typeof tcp, v: string | number) {
  const n = Number(v)
  if (n > 0 && n < 65536 && !list.value.includes(n)) list.value = [...list.value, n].sort((a, b) => a - b)
}
function addIp() {
  if (newIp.value.trim()) blocked.value.push({ value: newIp.value.trim(), note: newNote.value.trim() })
  newIp.value = newNote.value = ''
}

async function save() {
  if (enabled.value && !st.value.active && !(await confirmAction('Turn on the firewall', `Only the ports in the list stay open. SSH (${st.value.always_open.slice(0, -1).join(', ')}) and the panel port (${st.value.always_open.at(-1)}) always stay open.`, 'Turn on'))) return
  busy.value = true
  if (await attempt(() => put('/firewall', { enabled: enabled.value, tcp: tcp.value, udp: udp.value, blocked: blocked.value }), 'Firewall rules applied')) await load()
  busy.value = false
}
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Firewall') }}</h1><p>{{ $t('nftables rules for incoming traffic. Outgoing traffic is not filtered.') }}</p></div>
    <button class="btn primary" :disabled="busy || !st || !st.nft" @click="save"><span v-if="busy" class="spin" />{{ $t('Apply rules') }}</button>
  </div>
  <template v-if="st">
    <div v-if="!st.nft" class="note bad" style="margin-bottom: 16px">{{ $t('nftables is not installed on this server.') }}</div>
    <div v-else-if="st.other" class="note warn" style="margin-bottom: 16px">{{ $t('{0} is active on this server. Turn it off before you use the litePanel firewall.', [st.other]) }}</div>

    <div class="stack">
      <div class="card spread">
        <div>
          <h2 style="margin: 0">{{ $t('Firewall is {0}', [st.active ? $t('on') : $t('off')]) }}</h2>
          <div class="muted small">{{ $t('Always open: TCP {0} (SSH and the panel).', [st.always_open.join(', ')]) }}</div>
        </div>
        <label class="check"><input type="checkbox" v-model="enabled" />{{ $t('Turn on') }}</label>
      </div>

      <div class="grid g2">
        <div class="card">
          <h2>{{ $t('Open TCP ports') }}</h2>
          <div class="row" style="margin-bottom: 12px">
            <span v-for="p in tcp" :key="p" class="badge brand">{{ p }}<button class="btn ghost sm icon" style="height: 18px; width: 18px" @click="tcp = tcp.filter((x) => x !== p)"><Icon name="x" :size="12" /></button></span>
            <span v-if="!tcp.length" class="muted small">{{ $t('No extra ports.') }}</span>
          </div>
          <form class="row" @submit.prevent="addPort(tcp, newTcp); newTcp = ''">
            <input v-model="newTcp" type="number" min="1" max="65535" :placeholder="$t('Port')" style="width: 120px" />
            <button class="btn"><Icon name="plus" />{{ $t('Add') }}</button>
          </form>
          <div class="row" style="margin-top: 10px">
            <button v-for="[p, n] in common" :key="p" class="btn sm ghost" :disabled="tcp.includes(p)" @click="addPort(tcp, p)">{{ n }} {{ p }}</button>
          </div>
        </div>
        <div class="card">
          <h2>{{ $t('Open UDP ports') }}</h2>
          <div class="row" style="margin-bottom: 12px">
            <span v-for="p in udp" :key="p" class="badge brand">{{ p }}<button class="btn ghost sm icon" style="height: 18px; width: 18px" @click="udp = udp.filter((x) => x !== p)"><Icon name="x" :size="12" /></button></span>
            <span v-if="!udp.length" class="muted small">{{ $t('No UDP ports open.') }}</span>
          </div>
          <form class="row" @submit.prevent="addPort(udp, newUdp); newUdp = ''">
            <input v-model="newUdp" type="number" min="1" max="65535" :placeholder="$t('Port')" style="width: 120px" />
            <button class="btn"><Icon name="plus" />{{ $t('Add') }}</button>
          </form>
        </div>
      </div>

      <div class="card flush">
        <div class="card-head"><h2>{{ $t('Blocked IP addresses') }}</h2><span class="muted small">{{ $t('Single addresses or ranges like 203.0.113.0/24') }}</span></div>
        <table>
          <tbody>
            <tr v-for="(b, i) in blocked" :key="b.value">
              <td class="mono">{{ b.value }}</td><td class="muted">{{ b.note }}</td>
              <td class="actions"><button class="btn sm icon ghost danger" @click="blocked.splice(i, 1)"><Icon name="trash" :size="16" /></button></td>
            </tr>
          </tbody>
        </table>
        <form class="row" style="padding: 14px 18px; border-top: 1px solid var(--border)" @submit.prevent="addIp">
          <input v-model="newIp" :placeholder="$t('IP or range')" style="max-width: 220px" />
          <input v-model="newNote" :placeholder="$t('Note (optional)')" style="max-width: 260px" />
          <button class="btn"><Icon name="plus" />{{ $t('Block') }}</button>
        </form>
      </div>
      <p class="muted small">{{ $t('Changes take effect when you press Apply rules.') }}</p>
    </div>
  </template>
</template>
