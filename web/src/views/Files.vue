<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import { session, get, post, put, attempt, confirmAction, toast, bytes, date } from '../api'

const route = useRoute()
const router = useRouter()
const path = ref(String(route.query.path || ''))
const items = ref<any[]>([])
const loading = ref(false)
const error = ref('')
const picked = ref<Set<string>>(new Set())
const editing = ref<{ path: string; content: string; saving: boolean } | null>(null)
const naming = ref<{ mode: 'folder' | 'file' | 'rename'; value: string; from?: string } | null>(null)
const uploads = ref<{ name: string; pct: number; error?: string }[]>([])
const fileInput = ref<HTMLInputElement>()
const dragging = ref(false)
// Copy / cut and paste: kept while moving between folders.
const clip = ref<{ mode: 'copy' | 'move'; paths: string[]; from: string } | null>(null)
const busy = ref('')
const zipping = ref<{ names: string[]; name: string; format: string } | null>(null)
const perms = ref<{ name: string; mode: string } | null>(null)
const query = ref('')
const results = ref<any[] | null>(null)
const more = ref(false)
// Shortcuts to each website's folder (public_html in other panels).
const sites = ref<string[]>([])
async function loadSites() {
  try {
    const d = await get('/domains')
    sites.value = (Array.isArray(d) ? d : d.domains || []).filter((x: any) => x.kind !== 'alias').map((x: any) => x.name).sort()
  } catch {}
}
onMounted(loadSites)
const sitePath = (d: string) => `sites/${d}/public`
const ARCHIVE = /\.(zip|tar|tar\.gz|tgz|tar\.bz2|tbz2|tar\.xz|txz|gz)$/i

const crumbs = computed(() => {
  const parts = path.value.split('/').filter(Boolean)
  return parts.map((p, i) => ({ name: p, path: parts.slice(0, i + 1).join('/') }))
})
const join = (name: string) => (path.value ? `${path.value}/${name}` : name)

async function load() {
  loading.value = true
  error.value = ''
  picked.value = new Set()
  try {
    items.value = (await get(`/files?path=${encodeURIComponent(path.value)}`)).items
  } catch (e: any) {
    error.value = e.message
    items.value = []
  } finally {
    loading.value = false
  }
}

function go(p: string) {
  router.replace({ query: p ? { path: p } : {} })
}
watch(() => route.query.path, (p) => {
  path.value = String(p || '')
  load()
})
onMounted(load)

function open(it: any) {
  if (it.dir) return go(join(it.name))
  edit(it)
}

async function edit(it: any) {
  try {
    const r = await get(`/files/read?path=${encodeURIComponent(join(it.name))}`)
    editing.value = { path: join(it.name), content: r.content, saving: false }
  } catch (e: any) {
    toast(e.message, 'error')
  }
}

async function save() {
  if (!editing.value) return
  editing.value.saving = true
  const okd = await attempt(() => put('/files/write', { path: editing.value!.path, content: editing.value!.content }), 'Saved')
  if (editing.value) editing.value.saving = false
  if (okd) load()
}

function download(it: any) {
  window.location.href = `/api/files/download?path=${encodeURIComponent(join(it.name))}`
}

async function remove(names: string[]) {
  const what = names.length === 1 ? names[0] : `${names.length} items`
  if (!(await confirmAction('Delete', `Delete ${what}? Folders are deleted with everything inside. This cannot be undone.`, 'Delete'))) return
  if (await attempt(() => post('/files/delete', { paths: names.map(join) }), 'Deleted')) load()
}

async function submitName() {
  const n = naming.value
  if (!n) return
  const v = n.value.trim()
  if (!v || v.includes('/')) return toast('Enter a name without /', 'error')
  const okd =
    n.mode === 'rename'
      ? await attempt(() => post('/files/rename', { from: join(n.from!), to: join(v) }), 'Renamed')
      : await attempt(() => post('/files/new', { path: join(v), folder: n.mode === 'folder' }), n.mode === 'folder' ? 'Folder created' : 'File created')
  if (okd) {
    naming.value = null
    load()
  }
}

function cut(mode: 'copy' | 'move', names: string[]) {
  clip.value = { mode, paths: names.map(join), from: path.value }
  picked.value = new Set()
  toast(mode === 'copy' ? 'Copied. Open a folder and paste.' : 'Cut. Open a folder and paste.')
}

async function paste() {
  const c = clip.value
  if (!c) return
  if (c.mode === 'move' && !(await confirmAction('Move here', `Move ${c.paths.length} item(s) into this folder? Links and apps that use the old place stop working.`, 'Move'))) return
  busy.value = c.mode === 'copy' ? 'Copying…' : 'Moving…'
  const okd = await attempt(() => post(c.mode === 'copy' ? '/files/copy' : '/files/move', { paths: c.paths, dest: path.value }), c.mode === 'copy' ? 'Copied here' : 'Moved here')
  busy.value = ''
  if (okd) {
    if (c.mode === 'move') clip.value = null
    load()
  }
}

function startZip(names: string[]) {
  const base = names.length === 1 ? names[0].replace(/\.[^.]+$/, '') || names[0] : 'archive'
  zipping.value = { names, name: base, format: 'zip' }
}

async function compress() {
  const z = zipping.value
  if (!z) return
  const name = `${z.name.trim()}.${z.format}`
  if (!z.name.trim() || name.includes('/')) return toast('Enter a name without /', 'error')
  busy.value = 'Compressing…'
  zipping.value = null
  const okd = await attempt(() => post('/files/compress', { dir: path.value, names: z.names, name }), `${name} created`)
  busy.value = ''
  if (okd) load()
}

async function extract(it: any) {
  if (!(await confirmAction('Extract', `Extract ${it.name} into a new folder next to it? It uses disk space.`, 'Extract'))) return
  busy.value = 'Extracting…'
  try {
    const r = await post('/files/extract', { path: join(it.name) })
    toast(`Extracted to ${r.into}`)
    load()
  } catch (e: any) {
    toast(e.message, 'error')
  } finally {
    busy.value = ''
  }
}

// Permissions: 9 boxes (read, write, run for owner, group, others) and the number they make.
const bits = [256, 128, 64, 32, 16, 8, 4, 2, 1]
const permNum = computed(() => parseInt(perms.value?.mode || '0', 8) || 0)
function flip(b: number) {
  if (!perms.value) return
  perms.value.mode = (permNum.value ^ b).toString(8).padStart(3, '0')
}
async function savePerms() {
  const p = perms.value
  if (!p || !/^[0-7]{3,4}$/.test(p.mode)) return toast('Use three digits from 0 to 7, like 644', 'error')
  if (/[2367]$/.test(p.mode) && !(await confirmAction('Permissions', `With ${p.mode} anyone on the server can change ${p.name}. Use 644 for files or 755 for folders unless you really need this.`, 'Use anyway'))) return
  if (await attempt(() => post('/files/chmod', { path: join(p.name), mode: p.mode }), 'Permissions saved')) {
    perms.value = null
    load()
  }
}

async function search() {
  const q = query.value.trim()
  if (!q) { results.value = null; return }
  busy.value = 'Searching…'
  try {
    const r = await get(`/files/search?path=${encodeURIComponent(path.value)}&q=${encodeURIComponent(q)}`)
    results.value = r.items
    more.value = r.more
  } catch (e: any) {
    toast(e.message, 'error')
  } finally {
    busy.value = ''
  }
}
function openResult(r: any) {
  const dir = r.path.split('/').slice(0, -1).join('/')
  results.value = null
  query.value = ''
  if (r.dir) return go(r.path)
  go(dir)
}

function toggle(name: string) {
  const s = new Set(picked.value)
  s.has(name) ? s.delete(name) : s.add(name)
  picked.value = s
}
const allPicked = computed(() => items.value.length > 0 && picked.value.size === items.value.length)
const pickAll = () => (picked.value = allPicked.value ? new Set() : new Set(items.value.map((i) => i.name)))

function uploadOne(file: File, overwrite = false): Promise<void> {
  const entry = { name: file.name, pct: 0 } as { name: string; pct: number; error?: string }
  uploads.value.push(entry)
  return new Promise((resolve) => {
    const x = new XMLHttpRequest()
    x.open('POST', `/api/files/upload?dir=${encodeURIComponent(path.value)}&name=${encodeURIComponent(file.name)}&overwrite=${overwrite}`)
    x.setRequestHeader('X-LP', '1')
    x.setRequestHeader('Content-Type', 'application/octet-stream')
    x.upload.onprogress = (e) => {
      if (e.lengthComputable) entry.pct = Math.round((e.loaded / e.total) * 100)
    }
    x.onload = () => {
      if (x.status >= 200 && x.status < 300) entry.pct = 100
      else {
        let msg = `Upload failed (${x.status})`
        try {
          msg = JSON.parse(x.responseText).error || msg
        } catch {}
        if (x.status === 413) msg = 'This file is larger than the server accepts'
        entry.error = msg
      }
      resolve()
    }
    x.onerror = () => {
      entry.error = 'Upload failed'
      resolve()
    }
    x.send(file)
  })
}

async function uploadFiles(files: FileList | File[]) {
  const list = Array.from(files)
  if (!list.length) return
  const existing = new Set(items.value.map((i) => i.name))
  const clash = list.filter((f) => existing.has(f.name))
  let overwrite = false
  if (clash.length && !(overwrite = await confirmAction('Replace files', `${clash.map((f) => f.name).join(', ')} already exist${clash.length === 1 ? 's' : ''}. Replace?`, 'Replace'))) {
    return
  }
  for (const f of list) await uploadOne(f, overwrite)
  const failed = uploads.value.filter((u) => u.error).length
  if (!failed) {
    toast(list.length === 1 ? 'Uploaded' : `${list.length} files uploaded`)
    setTimeout(() => (uploads.value = uploads.value.filter((u) => u.error)), 1500)
  }
  load()
}

function onDrop(e: DragEvent) {
  dragging.value = false
  if (e.dataTransfer?.files?.length) uploadFiles(e.dataTransfer.files)
}
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Files') }}</h1><p>{{ $t('Everything in your account. Websites live in') }} <code>{{ $t('sites/&lt;domain&gt;/public') }}</code>.</p></div>
    <div class="row">
      <button class="btn" @click="naming = { mode: 'folder', value: '' }"><Icon name="folder" />{{ $t('New folder') }}</button>
      <button class="btn" @click="naming = { mode: 'file', value: '' }"><Icon name="file" />{{ $t('New file') }}</button>
      <button class="btn primary" @click="fileInput?.click()"><Icon name="upload" />{{ $t('Upload') }}</button>
      <input ref="fileInput" type="file" multiple hidden @change="uploadFiles(($event.target as HTMLInputElement).files!); ($event.target as HTMLInputElement).value = ''" />
    </div>
  </div>

  <div v-if="sites.length" class="site-links">
    <span class="muted small">{{ $t('Website folders (public_html):') }}</span>
    <button v-for="d in sites" :key="d" class="chip" :class="{ on: path === sitePath(d) || path.startsWith(sitePath(d) + '/') }" @click="go(sitePath(d))">
      <Icon name="globe" :size="14" />{{ d }}
    </button>
  </div>

  <div class="card flush" :class="{ dropping: dragging }" @dragover.prevent="dragging = true" @dragleave.self="dragging = false" @drop.prevent="onDrop">
    <div class="card-head">
      <div class="row crumbs">
        <a href="#" @click.prevent="go('')"><Icon name="folder" :size="15" /> {{ $t('/home/{0}', [session.user?.username]) }}</a>
        <template v-for="c in crumbs" :key="c.path"><span class="muted">/</span><a href="#" @click.prevent="go(c.path)">{{ c.name }}</a></template>
      </div>
      <div class="row">
        <form class="file-search" @submit.prevent="search">
          <Icon name="search" :size="15" />
          <input v-model="query" type="search" :placeholder="$t('Search in this folder')" @input="!query && (results = null)" />
        </form>
        <button class="btn sm ghost icon" :title="$t('Refresh')" @click="load"><Icon name="refresh" :size="15" /></button>
      </div>
    </div>
    <div v-if="picked.size || clip || busy" class="file-bar">
      <template v-if="picked.size">
        <span class="small">{{ $t('{0} selected', [picked.size]) }}</span>
        <button class="btn sm" @click="cut('copy', [...picked])"><Icon name="copy" :size="15" />{{ $t('Copy') }}</button>
        <button class="btn sm" @click="cut('move', [...picked])"><Icon name="cut" :size="15" />{{ $t('Cut') }}</button>
        <button class="btn sm" @click="startZip([...picked])"><Icon name="archive" :size="15" />{{ $t('Compress') }}</button>
        <button class="btn sm danger" @click="remove([...picked])"><Icon name="trash" :size="15" />{{ $t('Delete') }}</button>
      </template>
      <template v-else-if="clip && !busy">
        <span class="small">{{ $t(clip.mode === 'copy' ? '{0} item(s) to copy' : '{0} item(s) to move', [clip.paths.length]) }}</span>
        <button class="btn sm primary" @click="paste"><Icon name="paste" :size="15" />{{ $t('Paste here') }}</button>
        <button class="btn sm ghost" @click="clip = null">{{ $t('Cancel') }}</button>
      </template>
      <span v-if="busy" class="small row"><span class="spin" />{{ $t(busy) }}</span>
    </div>
    <div v-if="uploads.length" class="uploads">
      <div v-for="(u, i) in uploads" :key="i" class="row small" style="justify-content: space-between">
        <span>{{ u.name }}</span>
        <span v-if="u.error" style="color: var(--bad)">{{ u.error }}</span>
        <span v-else class="muted">{{ u.pct }}%</span>
      </div>
    </div>
    <div v-if="error" class="note bad" style="margin: 14px 18px">{{ error }}</div>
    <div v-if="results" class="table-wrap">
      <table>
        <thead><tr><th>{{ $t('Found') }}</th><th>{{ $t('Size') }}</th><th>{{ $t('Modified') }}</th><th></th></tr></thead>
        <tbody>
          <tr v-for="r in results" :key="r.path">
            <td><a href="#" class="row" style="gap: 8px; flex-wrap: nowrap" @click.prevent="openResult(r)"><Icon :name="r.dir ? 'folder' : 'file'" :size="16" /><span>{{ r.path }}</span></a></td>
            <td class="muted small">{{ r.dir ? '' : bytes(r.size) }}</td>
            <td class="muted small">{{ date(r.mtime) }}</td>
            <td class="actions"><button class="btn sm ghost" @click="openResult(r)">{{ $t(r.dir ? 'Open' : 'Show in folder') }}</button></td>
          </tr>
        </tbody>
      </table>
      <div v-if="!results.length" class="empty">{{ $t('Nothing found.') }}</div>
      <div v-else-if="more" class="empty small">{{ $t('Showing the first results. Search inside a smaller folder to see more.') }}</div>
    </div>
    <div v-else class="table-wrap">
      <table>
        <thead>
          <tr>
            <th style="width: 36px"><input type="checkbox" :checked="allPicked" @change="pickAll" /></th>
            <th>{{ $t('Name') }}</th><th>{{ $t('Size') }}</th><th>{{ $t('Modified') }}</th><th>{{ $t('Mode') }}</th><th></th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="path">
            <td></td>
            <td colspan="5"><a href="#" @click.prevent="go(crumbs.slice(0, -1).map((c) => c.name).join('/'))"><Icon name="up" :size="15" /> ..</a></td>
          </tr>
          <tr v-for="it in items" :key="it.name">
            <td><input type="checkbox" :checked="picked.has(it.name)" @change="toggle(it.name)" /></td>
            <td>
              <a href="#" class="row" style="gap: 8px; flex-wrap: nowrap" @click.prevent="open(it)">
                <Icon :name="it.dir ? 'folder' : 'file'" :size="16" /><span>{{ it.name }}</span>
                <span v-if="it.link" class="badge">{{ $t('link') }}</span>
              </a>
            </td>
            <td class="muted small">{{ it.dir ? '' : bytes(it.size) }}</td>
            <td class="muted small">{{ date(it.mtime) }}</td>
            <td class="mono muted">{{ it.mode }}</td>
            <td class="actions">
              <button v-if="!it.dir && ARCHIVE.test(it.name)" class="btn sm ghost icon" :title="$t('Extract')" @click="extract(it)"><Icon name="unarchive" :size="15" /></button>
              <button v-if="!it.dir" class="btn sm ghost icon" :title="$t('Download')" @click="download(it)"><Icon name="download" :size="15" /></button>
              <button class="btn sm ghost icon" :title="$t('Rename')" @click="naming = { mode: 'rename', value: it.name, from: it.name }"><Icon name="edit" :size="15" /></button>
              <button class="btn sm ghost icon" :title="$t('Permissions')" @click="perms = { name: it.name, mode: it.mode.padStart(3, '0') }"><Icon name="key" :size="15" /></button>
              <button class="btn sm ghost icon danger" :title="$t('Delete')" @click="remove([it.name])"><Icon name="trash" :size="15" /></button>
            </td>
          </tr>
        </tbody>
      </table>
      <div v-if="!loading && !items.length && !error" class="empty">{{ $t('This folder is empty. Drop files here to upload them.') }}</div>
      <div v-if="loading" class="empty"><span class="spin" /></div>
    </div>
  </div>

  <Modal v-if="naming" :title="$t(naming.mode === 'rename' ? 'Rename' : naming.mode === 'folder' ? 'New folder' : 'New file')" @close="naming = null">
    <form id="nm" @submit.prevent="submitName"><input v-model="naming.value" autofocus required maxlength="255" /></form>
    <template #foot>
      <button class="btn" @click="naming = null">{{ $t('Cancel') }}</button>
      <button class="btn primary" form="nm">{{ naming.mode === 'rename' ? $t('Rename') : $t('Create') }}</button>
    </template>
  </Modal>

  <Modal v-if="zipping" :title="$t('Compress')" @close="zipping = null">
    <form id="zp" class="form" @submit.prevent="compress">
      <p class="muted" style="margin: 0">{{ $t('{0} item(s) into one archive, in this folder.', [zipping.names.length]) }}</p>
      <label class="field"><span>{{ $t('Archive name') }}</span>
        <div class="row" style="flex-wrap: nowrap"><input v-model="zipping.name" autofocus required maxlength="200" />
          <select v-model="zipping.format" style="width: 8rem"><option value="zip">.zip</option><option value="tar.gz">.tar.gz</option></select></div>
      </label>
    </form>
    <template #foot>
      <button class="btn" @click="zipping = null">{{ $t('Cancel') }}</button>
      <button class="btn primary" form="zp">{{ $t('Compress') }}</button>
    </template>
  </Modal>

  <Modal v-if="perms" :title="$t('Permissions of {0}', [perms.name])" @close="perms = null">
    <form id="pm" class="form" @submit.prevent="savePerms">
      <table class="perm-grid">
        <thead><tr><th></th><th>{{ $t('Read') }}</th><th>{{ $t('Write') }}</th><th>{{ $t('Run') }}</th></tr></thead>
        <tbody>
          <tr v-for="(who, w) in ['Owner', 'Group', 'Others']" :key="who">
            <td>{{ $t(who) }}</td>
            <td v-for="k in 3" :key="k"><input type="checkbox" :checked="(permNum & bits[w * 3 + k - 1]) !== 0" @change="flip(bits[w * 3 + k - 1])" /></td>
          </tr>
        </tbody>
      </table>
      <label class="field"><span>{{ $t('As a number') }}</span><input v-model="perms.mode" class="mono" maxlength="4" style="max-width: 8rem" />
        <small>{{ $t('Usually 644 for files and 755 for folders.') }}</small></label>
    </form>
    <template #foot>
      <button class="btn" @click="perms = null">{{ $t('Cancel') }}</button>
      <button class="btn primary" form="pm">{{ $t('Save') }}</button>
    </template>
  </Modal>

  <Modal v-if="editing" :title="editing.path" wide @close="editing = null">
    <textarea v-model="editing.content" class="editor" spellcheck="false" @keydown.ctrl.s.prevent="save" @keydown.meta.s.prevent="save" />
    <template #foot>
      <span class="muted small grow">{{ $t('Ctrl+S saves') }}</span>
      <button class="btn" @click="editing = null">{{ $t('Close') }}</button>
      <button class="btn primary" :disabled="editing.saving" @click="save"><span v-if="editing.saving" class="spin" />{{ $t('Save') }}</button>
    </template>
  </Modal>
</template>
