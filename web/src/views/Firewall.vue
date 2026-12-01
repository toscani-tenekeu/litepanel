<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import { get, put, post, attempt, toast } from '../api'
import { t } from '../i18n'

const st = ref<any>(null)
const saved = ref<{ enabled: boolean; tcp: number[]; udp: number[] }>({ enabled: false, tcp: [], udp: [] })
const enabled = ref(false)
const tcp = ref<number[]>([])
const udp = ref<number[]>([])
const blocked = ref<{ value: string; note: string }[]>([])
const newTcp = ref('')
const newUdp = ref('')
const newIp = ref('')
const newNote = ref('')
const busy = ref(false)
const review = ref<{ risks: string[]; notes: string[] } | null>(null)
const trial = ref(0) // seconds left before new rules undo themselves
let timer: number | undefined

// Well-known ports, to name what listens and to suggest.
const NAMES: Record<string, string> = {
  'tcp/21': 'FTP', 'tcp/22': 'SSH', 'tcp/25': 'SMTP (mail between servers)', 'tcp/53': 'DNS', 'udp/53': 'DNS',
  'tcp/80': 'Websites (HTTP)', 'tcp/110': 'POP3', 'tcp/143': 'IMAP', 'tcp/443': 'Websites (HTTPS)', 'udp/443': 'HTTP/3',
  'tcp/465': 'SMTP over TLS (sending mail)', 'tcp/587': 'Submission (sending mail)', 'tcp/993': 'IMAP over TLS', 'tcp/995': 'POP3 over TLS',
  'tcp/3306': 'MariaDB / MySQL', 'tcp/5432': 'PostgreSQL', 'tcp/6379': 'Redis', 'tcp/27017': 'MongoDB', 'tcp/8443': 'HTTPS (alternate)',
}
// Databases and the like should not be reachable from the internet.
const PRIVATE = new Set(['tcp/3306', 'tcp/5432', 'tcp/6379', 'tcp/27017', 'tcp/11211'])
const nameOf = (proto: string, port: number) => NAMES[`${proto}/${port}`] || ''

async function load() {
  const r = await get('/firewall')
  st.value = r.status
  enabled.value = r.enabled
  tcp.value = r.tcp
  udp.value = r.udp
  blocked.value = r.blocked
  saved.value = { enabled: r.enabled, tcp: [...r.tcp], udp: [...r.udp] }
}
onMounted(load)
onBeforeUnmount(() => clearInterval(timer))

const always = computed<number[]>(() => st.value?.always_open || [])
function isOpen(proto: string, port: number) {
  if (proto === 'tcp') return always.value.includes(port) || tcp.value.includes(port)
  return udp.value.includes(port)
}
const services = computed(() =>
  (st.value?.listening || []).map((l: any) => ({
    ...l,
    name: nameOf(l.proto, l.port),
    always: l.proto === 'tcp' && always.value.includes(l.port),
    open: isOpen(l.proto, l.port),
    private: PRIVATE.has(`${l.proto}/${l.port}`),
  })),
)
// Running services the firewall would cut off (databases are left out on purpose).
const suggested = computed(() => services.value.filter((s: any) => !s.open && !s.private))

function open(proto: string, port: number) {
  if (proto === 'tcp') addPort(tcp, port)
  else addPort(udp, port)
}
function openSuggested() {
  for (const s of suggested.value) open(s.proto, s.port)
}

// A port, or a range like 30000-30099 (FTP passive ports, for example).
function addPort(list: typeof tcp, v: string | number) {
  const m = String(v).trim().match(/^(\d{1,5})(?:\s*[-:]\s*(\d{1,5}))?$/)
  const a = m ? Number(m[1]) : 0
  const b = m && m[2] ? Number(m[2]) : a
  if (!(a > 0 && b < 65536 && a <= b)) return toast('Use a port from 1 to 65535, or a range like 30000-30099', 'error')
  if (b - a >= 1000) return toast('A range can hold up to 1000 ports', 'error')
  const add: number[] = []
  for (let p = a; p <= b; p++) if (!list.value.includes(p)) add.push(p)
  list.value = [...list.value, ...add].sort((x, y) => x - y)
}
// Consecutive ports shown as one range.
function groups(list: number[]) {
  const out: { from: number; to: number }[] = []
  for (const p of [...list].sort((x, y) => x - y)) {
    const last = out[out.length - 1]
    if (last && p === last.to + 1) last.to = p
    else out.push({ from: p, to: p })
  }
  return out
}
const rangeLabel = (g: { from: number; to: number }) => (g.from === g.to ? String(g.from) : `${g.from}-${g.to}`)
const without = (list: number[], g: { from: number; to: number }) => list.filter((x) => x < g.from || x > g.to)
function addIp() {
  const v = newIp.value.trim()
  if (!v) return
  if (blocked.value.some((b) => b.value === v)) return toast('Already blocked', 'error')
  blocked.value.push({ value: v, note: newNote.value.trim() })
  newIp.value = newNote.value = ''
}

// What could go wrong with these rules, from what runs on the server now. The admin decides.
function risks() {
  const r: string[] = []
  const n: string[] = []
  if (enabled.value) {
    for (const s of services.value) {
      if (!s.open && !s.private) r.push(t('{0} ({1} {2}, {3}) is running but its port is closed: it becomes unreachable.', [s.name || s.process, s.proto.toUpperCase(), s.port, s.process]))
    }
    for (const s of services.value) {
      if (s.open && s.private && !s.always) r.push(t('{0} (port {1}) is open to the internet. Databases are safer reachable from this server only.', [s.name, s.port]))
    }
    for (const b of blocked.value) {
      const m = b.value.match(/\/(\d+)$/)
      const bits = m ? Number(m[1]) : null
      if (bits !== null && ((b.value.includes(':') && bits < 32) || (!b.value.includes(':') && bits < 8))) {
        r.push(t('{0} blocks a very large range of addresses.', [b.value]))
      }
    }
    if (!saved.value.enabled) n.push(t('Only the ports in the list stay open. SSH and the panel port ({0}) always stay open.', [always.value.join(', ')]))
  } else if (saved.value.enabled) {
    r.push(t('Turning the firewall off leaves every port of every service reachable from the internet.'))
  }
  for (const p of saved.value.tcp) {
    if (!tcp.value.includes(p) && services.value.some((s: any) => s.proto === 'tcp' && s.port === p)) {
      r.push(t('Closing TCP {0} cuts off {1}, which is running.', [p, nameOf('tcp', p) || t('a service')]))
    }
  }
  return { risks: r, notes: n }
}

function save() {
  review.value = risks()
}

async function apply() {
  review.value = null
  busy.value = true
  try {
    const r = await put('/firewall', { enabled: enabled.value, tcp: tcp.value, udp: udp.value, blocked: blocked.value })
    trial.value = r.trial || 60
    clearInterval(timer)
    timer = window.setInterval(() => {
      trial.value--
      if (trial.value <= 0) {
        clearInterval(timer)
        toast('The new rules were not kept, so the previous ones are back.', 'error')
        load()
      }
    }, 1000)
    await load().catch(() => {})
  } catch (e: any) {
    toast(e.message, 'error')
  } finally {
    busy.value = false
  }
}

async function keep() {
  clearInterval(timer)
  trial.value = 0
  if (await attempt(() => post('/firewall/confirm'), 'Firewall rules saved')) await load()
}
async function undo() {
  clearInterval(timer)
  trial.value = 0
  if (await attempt(() => post('/firewall/revert'), 'Previous rules are back')) await load()
}
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Firewall') }}</h1><p>{{ $t('nftables rules for incoming traffic. Outgoing traffic is not filtered.') }}</p></div>
    <button class="btn primary" :disabled="busy || !st || !st.nft || trial > 0" @click="save"><span v-if="busy" class="spin" />{{ $t('Apply rules') }}</button>
  </div>

  <div v-if="trial > 0" class="note warn trial">
    <div>
      <b>{{ $t('Trying the new rules.') }}</b>
      {{ $t('If this page still works, keep them. Otherwise they undo themselves in {0} s.', [trial]) }}
    </div>
    <div class="row">
      <button class="btn sm primary" @click="keep"><Icon name="check" :size="15" />{{ $t('Keep these rules') }}</button>
      <button class="btn sm" @click="undo">{{ $t('Undo now') }}</button>
    </div>
  </div>

  <template v-if="st">
    <div v-if="!st.nft" class="note bad">{{ $t('nftables is not installed on this server.') }}</div>
    <div v-else-if="st.other" class="note warn">{{ $t('{0} is active on this server. Turn it off before you use the litePanel firewall.', [st.other]) }}</div>

    <div class="stack">
      <div class="card spread">
        <div>
          <h2 style="margin: 0">{{ $t('Firewall is {0}', [st.active ? $t('on') : $t('off')]) }}</h2>
          <div class="muted small">{{ $t('Always open: TCP {0} (SSH and the panel).', [always.join(', ')]) }}</div>
        </div>
        <label class="check"><input type="checkbox" v-model="enabled" />{{ $t('Turn on') }}</label>
      </div>

      <div class="card flush">
        <div class="card-head">
          <h2>{{ $t('Services on this server') }}</h2>
          <button v-if="suggested.length" class="btn sm" @click="openSuggested"><Icon name="plus" :size="15" />{{ $t('Open the {0} suggested', [suggested.length]) }}</button>
        </div>
        <div class="table-wrap">
          <table>
            <thead><tr><th>{{ $t('Port') }}</th><th>{{ $t('Service') }}</th><th>{{ $t('Program') }}</th><th>{{ $t('From the internet') }}</th><th></th></tr></thead>
            <tbody>
              <tr v-for="s in services" :key="s.proto + s.port">
                <td class="mono">{{ s.proto.toUpperCase() }} {{ s.port }}</td>
                <td>{{ s.name ? $t(s.name) : '-' }}</td>
                <td class="mono muted">{{ s.process }}</td>
                <td>
                  <span v-if="s.always" class="badge brand">{{ $t('Always open') }}</span>
                  <span v-else-if="s.open && s.private" class="badge warn">{{ $t('Open (not advised)') }}</span>
                  <span v-else-if="s.open" class="badge ok">{{ $t('Open') }}</span>
                  <span v-else-if="s.private" class="badge">{{ $t('Closed (advised)') }}</span>
                  <span v-else class="badge bad">{{ enabled ? $t('Closed') : $t('Closed when the firewall is on') }}</span>
                </td>
                <td class="actions">
                  <button v-if="!s.open" class="btn sm" @click="open(s.proto, s.port)">{{ $t('Open') }}</button>
                  <button v-else-if="!s.always" class="btn sm ghost" @click="s.proto === 'tcp' ? (tcp = tcp.filter((x) => x !== s.port)) : (udp = udp.filter((x) => x !== s.port))">{{ $t('Close') }}</button>
                </td>
              </tr>
            </tbody>
          </table>
          <div v-if="!services.length" class="empty">{{ $t('No service listens on a public address.') }}</div>
        </div>
      </div>

      <div class="grid g2">
        <div class="card">
          <h2>{{ $t('Open TCP ports') }}</h2>
          <div class="row" style="margin-bottom: 12px">
            <span v-for="g in groups(tcp)" :key="g.from" class="badge brand">{{ rangeLabel(g) }}<button class="btn ghost sm icon" style="height: 18px; width: 18px" :aria-label="$t('Close')" @click="tcp = without(tcp, g)"><Icon name="x" :size="12" /></button></span>
            <span v-if="!tcp.length" class="muted small">{{ $t('No extra ports.') }}</span>
          </div>
          <form class="row" @submit.prevent="addPort(tcp, newTcp); newTcp = ''">
            <input v-model="newTcp" inputmode="numeric" :placeholder="$t('Port or range')" style="width: 150px" />
            <button class="btn"><Icon name="plus" />{{ $t('Add') }}</button>
          </form>
        </div>
        <div class="card">
          <h2>{{ $t('Open UDP ports') }}</h2>
          <div class="row" style="margin-bottom: 12px">
            <span v-for="g in groups(udp)" :key="g.from" class="badge brand">{{ rangeLabel(g) }}<button class="btn ghost sm icon" style="height: 18px; width: 18px" :aria-label="$t('Close')" @click="udp = without(udp, g)"><Icon name="x" :size="12" /></button></span>
            <span v-if="!udp.length" class="muted small">{{ $t('No UDP ports open.') }}</span>
          </div>
          <form class="row" @submit.prevent="addPort(udp, newUdp); newUdp = ''">
            <input v-model="newUdp" inputmode="numeric" :placeholder="$t('Port or range')" style="width: 150px" />
            <button class="btn"><Icon name="plus" />{{ $t('Add') }}</button>
          </form>
        </div>
      </div>

      <div class="card flush">
        <div class="card-head"><h2>{{ $t('Blocked IP addresses') }}</h2><span class="muted small">{{ $t('Single addresses or ranges like 203.0.113.0/24') }}</span></div>
        <table v-if="blocked.length">
          <tbody>
            <tr v-for="(b, i) in blocked" :key="b.value">
              <td class="mono">{{ b.value }}</td><td class="muted">{{ b.note }}</td>
              <td class="actions"><button class="btn sm icon ghost danger" :aria-label="$t('Remove')" @click="blocked.splice(i, 1)"><Icon name="trash" :size="16" /></button></td>
            </tr>
          </tbody>
        </table>
        <form class="row" style="padding-top: 1rem" @submit.prevent="addIp">
          <input v-model="newIp" :placeholder="$t('IP or range')" style="max-width: 220px" />
          <input v-model="newNote" :placeholder="$t('Note (optional)')" style="max-width: 260px" />
          <button class="btn"><Icon name="plus" />{{ $t('Block') }}</button>
        </form>
      </div>
      <p class="muted small">{{ $t('Apply rules shows what changes first. New rules are tried for a minute: keep them, or they undo themselves, so a mistake can never lock you out.') }}</p>
    </div>
  </template>

  <Modal v-if="review" :title="$t('Apply these rules?')" @close="review = null">
    <div class="form">
      <div v-if="review.risks.length" class="note bad">
        <b>{{ $t('Check these first:') }}</b>
        <ul style="margin: 6px 0 0; padding-left: 18px"><li v-for="r in review.risks" :key="r">{{ r }}</li></ul>
      </div>
      <div v-else class="note ok">{{ $t('Nothing running on this server is cut off by these rules.') }}</div>
      <p v-for="n in review.notes" :key="n" class="muted" style="margin: 0">{{ n }}</p>
      <p class="muted small" style="margin: 0">{{ $t('The rules are tried for a minute first. If you lose access, they undo themselves.') }}</p>
    </div>
    <template #foot>
      <button class="btn" @click="review = null">{{ $t('Cancel') }}</button>
      <button v-if="suggested.length && enabled" class="btn" @click="openSuggested(); review = risks()">{{ $t('Open the suggested ports') }}</button>
      <button class="btn primary" :class="{ danger: review.risks.length }" @click="apply">{{ review.risks.length ? $t('Apply anyway') : $t('Apply') }}</button>
    </template>
  </Modal>
</template>
