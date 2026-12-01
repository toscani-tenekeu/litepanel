<script setup lang="ts">
import { computed, defineAsyncComponent, h, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon from '../components/Icon.vue'
import Modal from '../components/Modal.vue'
import FileIcon from '../components/files/FileIcon.vue'
import ContextMenu, { type MenuItem } from '../components/files/ContextMenu.vue'
import { KINDS, kindOf, isText, isArchive, archiveTool, isMedia } from '../components/files/kinds'
// Tools from addons, loaded only when used.
const CodeEditor = defineAsyncComponent({ loader: () => import('../components/files/CodeEditor.vue'), loadingComponent: { render: () => h('div', { class: 'empty' }, [h('span', { class: 'spin' })]) }, delay: 0 })
const MediaViewer = defineAsyncComponent(() => import('../components/files/MediaViewer.vue'))
const ArchiveBrowser = defineAsyncComponent(() => import('../components/files/ArchiveBrowser.vue'))
import { session, get, post, put, attempt, confirmAction, toast, bytes, date } from '../api'
import { t } from '../i18n'

// A file explorer like on a computer: click selects, double click opens, right click
// shows every action, keyboard shortcuts, three layouts.
const route = useRoute()
const router = useRouter()
const path = ref(String(route.query.path || ''))
const items = ref<any[]>([])
const loading = ref(false)
const error = ref('')
const sel = ref<Set<string>>(new Set())
let anchor = ''
const renaming = ref<{ from: string; value: string } | null>(null)
const creating = ref<{ dir: boolean; value: string } | null>(null)
const editing = ref<{ path: string; content: string; saving: boolean } | null>(null)
const uploads = ref<{ name: string; pct: number; error?: string }[]>([])
const fileInput = ref<HTMLInputElement>()
const pane = ref<HTMLDivElement>()
const dropping = ref(false)
const clip = ref<{ mode: 'copy' | 'move'; paths: string[]; from: string } | null>(null)
const busy = ref('')
const zipping = ref<{ names: string[]; name: string; format: string } | null>(null)
const perms = ref<{ name: string; mode: string } | null>(null)
const props_ = ref<any>(null)
const query = ref('')
const results = ref<any[] | null>(null)
const more = ref(false)
const menu = ref<{ x: number; y: number; items: MenuItem[] } | null>(null)
const editingPath = ref(false)
const pathText = ref('')
const touch = window.matchMedia?.('(pointer: coarse)').matches

// File tools this account has (from installed addons it is allowed to use).
const tools = computed<string[]>(() => session.file_tools || [])
const has = (t: string) => tools.value.includes(t)
const canArchive = (name: string) => {
  const t = archiveTool(name)
  return !!t && has(t)
}
const formats = computed(() => [...(has('zip') ? ['zip'] : []), ...(has('tar') ? ['tar.gz', 'tar.xz'] : []), ...(has('7z') ? ['7z'] : [])])
const viewing = ref<{ names: string[]; start: string } | null>(null)
const browsing = ref<string | null>(null)
const thumb = (it: any) => view.value === 'grid' && has('media') && kindOf(it.name) === 'image' && (it.size || 0) < 8 * 1024 * 1024 && (it.size || 0) > 0

// ---- layout and sorting, remembered in this browser ----
type View = 'grid' | 'list' | 'compact'
const store = (k: string, v?: string) => {
  try {
    if (v === undefined) return localStorage.getItem(k)
    localStorage.setItem(k, v)
  } catch {}
  return null
}
const view = ref<View>((store('lp-files-view') as View) || 'grid')
watch(view, (v) => store('lp-files-view', v))
const sortKey = ref<'name' | 'size' | 'mtime' | 'kind'>((store('lp-files-sort') as any) || 'name')
const sortDesc = ref(store('lp-files-desc') === '1')
watch([sortKey, sortDesc], ([k, d]) => {
  store('lp-files-sort', k)
  store('lp-files-desc', d ? '1' : '0')
})
function sortBy(k: typeof sortKey.value) {
  if (sortKey.value === k) sortDesc.value = !sortDesc.value
  else {
    sortKey.value = k
    sortDesc.value = k === 'mtime' || k === 'size'
  }
}
const shown = computed(() => {
  const k = sortKey.value
  const dir = sortDesc.value ? -1 : 1
  return [...items.value].sort((a, b) => {
    if (a.dir !== b.dir) return a.dir ? -1 : 1
    let r = 0
    if (k === 'size') r = (a.size || 0) - (b.size || 0)
    else if (k === 'mtime') r = (a.mtime || 0) - (b.mtime || 0)
    else if (k === 'kind') r = kindOf(a.name).localeCompare(kindOf(b.name))
    if (!r) r = a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' })
    return r * dir
  })
})

// ---- places: home, website folders, recent ----
const sites = ref<string[]>([])
const sitePath = (d: string) => `sites/${d}/public`
const isSiteFolder = (name: string) => path.value === 'sites' || (path.value.startsWith('sites/') && path.value.split('/').length === 2 && name === 'public')
const recent = ref<string[]>(JSON.parse(store('lp-files-recent') || '[]'))
function remember(p: string) {
  if (!p) return
  recent.value = [p, ...recent.value.filter((x) => x !== p)].slice(0, 6)
  store('lp-files-recent', JSON.stringify(recent.value))
}
async function loadSites() {
  try {
    const d = await get('/domains')
    sites.value = (Array.isArray(d) ? d : d.domains || []).filter((x: any) => x.kind !== 'alias').map((x: any) => x.name).sort()
  } catch {}
}

// ---- navigation ----
const crumbs = computed(() => {
  const parts = path.value.split('/').filter(Boolean)
  return parts.map((p, i) => ({ name: p, path: parts.slice(0, i + 1).join('/') }))
})
const join = (name: string) => (path.value ? `${path.value}/${name}` : name)
const parent = computed(() => path.value.split('/').slice(0, -1).join('/'))

async function load() {
  loading.value = true
  error.value = ''
  try {
    items.value = (await get(`/files?path=${encodeURIComponent(path.value)}`)).items
    const keep = new Set(items.value.map((i) => i.name))
    sel.value = new Set([...sel.value].filter((n) => keep.has(n)))
  } catch (e: any) {
    error.value = e.message
    items.value = []
  } finally {
    loading.value = false
  }
}
function go(p: string) {
  if (p === path.value) return load()
  router.push({ query: p ? { path: p } : {} })
}
watch(() => route.query.path, (p) => {
  path.value = String(p || '')
  sel.value = new Set()
  results.value = null
  remember(path.value)
  load()
  nextTick(() => pane.value?.focus())
})
onMounted(() => {
  load()
  loadSites()
  remember(path.value)
  pane.value?.focus()
})

function startPathEdit() {
  pathText.value = '/' + path.value
  editingPath.value = true
  nextTick(() => (document.querySelector('.fx-path input') as HTMLInputElement)?.select())
}
function submitPath() {
  editingPath.value = false
  go(pathText.value.replace(/^\/+|\/+$/g, '').replace(/\/{2,}/g, '/'))
}

// ---- selection ----
function click(e: MouseEvent, it: any) {
  if (touch && !e.ctrlKey && !e.metaKey && !e.shiftKey && !sel.value.size) return open(it)
  const s = new Set(e.ctrlKey || e.metaKey ? sel.value : [])
  if (e.shiftKey && anchor) {
    const names = shown.value.map((i) => i.name)
    const [a, b] = [names.indexOf(anchor), names.indexOf(it.name)].sort((x, y) => x - y)
    if (a >= 0) names.slice(a, b + 1).forEach((n) => s.add(n))
  } else if ((e.ctrlKey || e.metaKey) && s.has(it.name)) {
    s.delete(it.name)
  } else {
    s.add(it.name)
    anchor = it.name
  }
  sel.value = s
}
function clearSel(e: MouseEvent) {
  if (e.target === e.currentTarget) sel.value = new Set()
}
const selected = computed(() => shown.value.filter((i) => sel.value.has(i.name)))
const selSize = computed(() => selected.value.reduce((n, i) => n + (i.dir ? 0 : i.size || 0), 0))

// ---- open ----
function open(it: any) {
  if (it.dir) return go(join(it.name))
  if (isMedia(it.name) && has('media')) return showMedia(it)
  if (canArchive(it.name)) return (browsing.value = join(it.name))
  if (isText(it.name)) return edit(it)
  download(it)
}
function showMedia(it: any) {
  viewing.value = { names: shown.value.filter((i) => !i.dir && isMedia(i.name)).map((i) => i.name), start: it.name }
}
// The editor opens at once with a spinner, then fills in when the file has arrived.
async function edit(it: any) {
  const path = join(it.name)
  editing.value = { path, content: '', saving: false, loading: true } as any
  try {
    const r = await get(`/files/read?path=${encodeURIComponent(path)}`)
    if (editing.value?.path === path) editing.value = { path, content: r.content, saving: false }
  } catch (e: any) {
    editing.value = null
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

// ---- actions ----
async function remove(names: string[]) {
  if (!names.length) return
  const what = names.length === 1 ? names[0] : t('{0} items', [names.length])
  if (!(await confirmAction('Delete', `Delete ${what}? Folders are deleted with everything inside. This cannot be undone.`, 'Delete'))) return
  if (await attempt(() => post('/files/delete', { paths: names.map(join) }), 'Deleted')) {
    sel.value = new Set()
    load()
  }
}
function startRename(name?: string) {
  const n = name || [...sel.value][0]
  if (!n) return
  renaming.value = { from: n, value: n }
  nextTick(() => {
    const el = document.querySelector('.fx-rename') as HTMLInputElement | null
    if (!el) return
    el.focus()
    const dot = n.lastIndexOf('.')
    el.setSelectionRange(0, dot > 0 ? dot : n.length)
  })
}
async function submitRename() {
  const r = renaming.value
  if (!r) return
  renaming.value = null
  const v = r.value.trim()
  if (!v || v === r.from) return
  if (v.includes('/')) return toast('Enter a name without /', 'error')
  if (await attempt(() => post('/files/rename', { from: join(r.from), to: join(v) }), 'Renamed')) {
    sel.value = new Set([v])
    load()
  }
}
function startCreate(dir: boolean) {
  creating.value = { dir, value: dir ? t('New folder') : 'new-file.txt' }
  nextTick(() => (document.querySelector('.fx-create') as HTMLInputElement)?.select())
}
async function submitCreate() {
  const c = creating.value
  if (!c) return
  creating.value = null
  const v = c.value.trim()
  if (!v) return
  if (v.includes('/')) return toast('Enter a name without /', 'error')
  if (await attempt(() => post('/files/new', { path: join(v), folder: c.dir }), c.dir ? 'Folder created' : 'File created')) {
    sel.value = new Set([v])
    load()
  }
}
function cut(mode: 'copy' | 'move', names = [...sel.value]) {
  if (!names.length) return
  clip.value = { mode, paths: names.map(join), from: path.value }
  toast(mode === 'copy' ? t('{0} item(s) copied', [names.length]) : t('{0} item(s) cut', [names.length]))
}
async function paste(into = path.value) {
  const c = clip.value
  if (!c) return
  if (c.mode === 'move' && c.from === into) return toast('These items are already here', 'error')
  if (c.mode === 'move' && !(await confirmAction('Move here', `Move ${c.paths.length} item(s) into ${into || 'your home'}? Links and apps that use the old place stop working.`, 'Move'))) return
  busy.value = c.mode === 'copy' ? 'Copying…' : 'Moving…'
  const okd = await attempt(() => post(c.mode === 'copy' ? '/files/copy' : '/files/move', { paths: c.paths, dest: into }), c.mode === 'copy' ? 'Copied' : 'Moved')
  busy.value = ''
  if (okd) {
    if (c.mode === 'move') clip.value = null
    load()
  }
}
function startZip(names = [...sel.value]) {
  if (!names.length) return
  const base = names.length === 1 ? names[0].replace(/\.[^.]+$/, '') || names[0] : 'archive'
  if (!formats.value.length) return
  zipping.value = { names, name: base, format: formats.value[0] }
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
    toast(t('Extracted to {0}', [r.into]))
    load()
  } catch (e: any) {
    toast(e.message, 'error')
  } finally {
    busy.value = ''
  }
}
const bits = [256, 128, 64, 32, 16, 8, 4, 2, 1]
const permNum = computed(() => parseInt(perms.value?.mode || '0', 8) || 0)
function flip(b: number) {
  if (perms.value) perms.value.mode = (permNum.value ^ b).toString(8).padStart(3, '0')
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

// ---- search ----
async function search() {
  const q = query.value.trim()
  if (!q) return (results.value = null)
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
  sel.value = new Set([r.path.split('/').pop()])
  go(dir)
}

// ---- upload (button, drop from the computer) ----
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
  if (clash.length && !(overwrite = await confirmAction('Replace files', `${clash.map((f) => f.name).join(', ')} already exist${clash.length === 1 ? 's' : ''}. Replace?`, 'Replace'))) return
  for (const f of list) await uploadOne(f, overwrite)
  if (!uploads.value.some((u) => u.error)) {
    toast(list.length === 1 ? 'Uploaded' : t('{0} files uploaded', [list.length]))
    setTimeout(() => (uploads.value = uploads.value.filter((u) => u.error)), 1500)
  }
  load()
}

// ---- drag items onto a folder to move them; drop files from the computer to upload ----
const dragOver = ref('')
function dragStart(e: DragEvent, it: any) {
  if (!sel.value.has(it.name)) sel.value = new Set([it.name])
  e.dataTransfer?.setData('application/x-lp-files', JSON.stringify([...sel.value].map(join)))
  e.dataTransfer!.effectAllowed = 'move'
}
async function dropOn(e: DragEvent, it: any | null) {
  dropping.value = false
  dragOver.value = ''
  const inner = e.dataTransfer?.getData('application/x-lp-files')
  if (inner) {
    if (!it?.dir) return
    const paths: string[] = JSON.parse(inner)
    const dest = join(it.name)
    if (paths.includes(dest)) return
    if (!(await confirmAction('Move', `Move ${paths.length} item(s) into ${it.name}?`, 'Move'))) return
    if (await attempt(() => post('/files/move', { paths, dest }), 'Moved')) load()
    return
  }
  if (e.dataTransfer?.files?.length) uploadFiles(e.dataTransfer.files)
}

// ---- right-click menus ----
function itemMenu(e: MouseEvent, it: any) {
  if (!sel.value.has(it.name)) {
    sel.value = new Set([it.name])
    anchor = it.name
  }
  const many = sel.value.size > 1
  const list: MenuItem[] = many
    ? [
        { label: 'Copy', icon: 'copy', keys: 'Ctrl+C', run: () => cut('copy') },
        { label: 'Cut', icon: 'cut', keys: 'Ctrl+X', run: () => cut('move') },
        ...(formats.value.length ? [{ label: 'Compress…', icon: 'archive', run: () => startZip() }] : []),
        { sep: true },
        { label: 'Delete', icon: 'trash', keys: 'Del', danger: true, run: () => remove([...sel.value]) },
      ]
    : [
        ...(it.dir
          ? [{ label: 'Open', icon: 'folder', keys: 'Enter', run: () => open(it) }]
          : [
              ...(isMedia(it.name) && has('media') ? [{ label: 'Preview', icon: 'play', keys: 'Enter', run: () => showMedia(it) }] : []),
              ...(canArchive(it.name) ? [{ label: 'Browse contents', icon: 'archive', keys: 'Enter', run: () => (browsing.value = join(it.name)) }] : []),
              ...(isText(it.name) ? [{ label: has('code') ? 'Open in the code editor' : 'Edit', icon: 'edit', run: () => edit(it) }] : []),
              { label: 'Download', icon: 'download', run: () => download(it) },
            ]),
        ...(it.dir && clip.value ? [{ label: 'Paste into this folder', icon: 'paste', run: () => paste(join(it.name)) }] : []),
        ...(!it.dir && canArchive(it.name) ? [{ label: 'Extract here', icon: 'unarchive', run: () => extract(it) }] : []),
        { sep: true },
        { label: 'Copy', icon: 'copy', keys: 'Ctrl+C', run: () => cut('copy') },
        { label: 'Cut', icon: 'cut', keys: 'Ctrl+X', run: () => cut('move') },
        { label: 'Rename', icon: 'edit', keys: 'F2', run: () => startRename(it.name) },
        ...(formats.value.length ? [{ label: 'Compress…', icon: 'archive', run: () => startZip([it.name]) }] : []),
        { label: 'Permissions…', icon: 'key', run: () => (perms.value = { name: it.name, mode: (it.mode || '644').padStart(3, '0') }) },
        { label: 'Properties', icon: 'list', run: () => (props_.value = it) },
        { sep: true },
        { label: 'Delete', icon: 'trash', keys: 'Del', danger: true, run: () => remove([it.name]) },
      ]
  menu.value = { x: e.clientX, y: e.clientY, items: list }
}
function paneMenu(e: MouseEvent) {
  if ((e.target as HTMLElement).closest('.fx-item')) return
  sel.value = new Set()
  menu.value = {
    x: e.clientX,
    y: e.clientY,
    items: [
      { label: 'New folder', icon: 'folder', keys: 'Ctrl+Shift+N', run: () => startCreate(true) },
      { label: 'New file', icon: 'file', run: () => startCreate(false) },
      { label: 'Upload files…', icon: 'upload', run: () => fileInput.value?.click() },
      { sep: true },
      { label: clip.value ? t('Paste ({0})', [clip.value.paths.length]) : 'Paste', icon: 'paste', keys: 'Ctrl+V', disabled: !clip.value, run: () => paste() },
      { label: 'Select all', icon: 'check', keys: 'Ctrl+A', run: () => (sel.value = new Set(items.value.map((i) => i.name))) },
      { sep: true },
      { label: 'Large icons', icon: view.value === 'grid' ? 'check' : undefined, run: () => (view.value = 'grid') },
      { label: 'Details', icon: view.value === 'list' ? 'check' : undefined, run: () => (view.value = 'list') },
      { label: 'Small icons', icon: view.value === 'compact' ? 'check' : undefined, run: () => (view.value = 'compact') },
      { sep: true },
      { label: 'Refresh', icon: 'refresh', keys: 'F5', run: load },
    ],
  }
}

// ---- keyboard ----
function cols() {
  if (view.value === 'list') return 1
  const grid = pane.value?.querySelector('.fx-items') as HTMLElement | null
  const first = grid?.querySelector('.fx-item') as HTMLElement | null
  if (!grid || !first) return 1
  return Math.max(1, Math.round(grid.clientWidth / first.offsetWidth))
}
function moveSel(step: number, extend: boolean) {
  const names = shown.value.map((i) => i.name)
  if (!names.length) return
  const cur = names.indexOf([...sel.value].pop() || '')
  const next = cur < 0 ? 0 : Math.max(0, Math.min(names.length - 1, cur + step))
  const s = new Set(extend ? sel.value : [])
  s.add(names[next])
  sel.value = s
  if (!extend) anchor = names[next]
  nextTick(() => pane.value?.querySelector('.fx-item.on:last-of-type, .fx-item.on')?.scrollIntoView({ block: 'nearest' }))
}
function onKey(e: KeyboardEvent) {
  if (renaming.value || creating.value || editingPath.value || menu.value || viewing.value || browsing.value || editing.value) return
  if ((e.target as HTMLElement).closest('input, textarea, select')) return
  const ctrl = e.ctrlKey || e.metaKey
  const one = selected.value.length === 1 ? selected.value[0] : null
  if (e.key === 'Enter' && one) open(one)
  else if (e.key === 'Delete') remove([...sel.value])
  else if (e.key === 'F2' && one) startRename(one.name)
  else if (e.key === 'Backspace' && path.value) go(parent.value)
  else if (e.key === 'F5') load()
  else if (e.key === 'Escape') sel.value = new Set()
  else if (ctrl && e.key.toLowerCase() === 'a') sel.value = new Set(items.value.map((i) => i.name))
  else if (ctrl && e.key.toLowerCase() === 'c') cut('copy')
  else if (ctrl && e.key.toLowerCase() === 'x') cut('move')
  else if (ctrl && e.key.toLowerCase() === 'v') paste()
  else if (ctrl && e.shiftKey && e.key.toLowerCase() === 'n') startCreate(true)
  else if (e.key === 'ArrowDown') moveSel(cols(), e.shiftKey)
  else if (e.key === 'ArrowUp') moveSel(-cols(), e.shiftKey)
  else if (e.key === 'ArrowRight' && view.value !== 'list') moveSel(1, e.shiftKey)
  else if (e.key === 'ArrowLeft' && view.value !== 'list') moveSel(-1, e.shiftKey)
  else return
  e.preventDefault()
}
onMounted(() => window.addEventListener('keydown', onKey))
onBeforeUnmount(() => window.removeEventListener('keydown', onKey))

const kindLabel = (it: any) => t(KINDS[it.dir ? 'folder' : kindOf(it.name)]?.label || 'File')
const iconSize = computed(() => (view.value === 'grid' ? 56 : view.value === 'compact' ? 22 : 24))
</script>

<template>
  <div class="page-head">
    <div><h1>{{ $t('Files') }}</h1><p>{{ $t('Double-click to open, right-click for every action. Websites live in') }} <code>sites/&lt;domain&gt;/public</code>.</p></div>
    <div class="row">
      <button class="btn" @click="startCreate(true)"><Icon name="folder" />{{ $t('New folder') }}</button>
      <button class="btn primary" @click="fileInput?.click()"><Icon name="upload" />{{ $t('Upload') }}</button>
      <input ref="fileInput" type="file" multiple hidden @change="uploadFiles(($event.target as HTMLInputElement).files!); ($event.target as HTMLInputElement).value = ''" />
    </div>
  </div>

  <div class="card flush fx">
    <!-- toolbar -->
    <div class="fx-bar">
      <div class="row fx-nav">
        <button class="btn sm ghost icon" :title="$t('Back')" @click="router.back()"><Icon name="chevron" :size="16" style="transform: rotate(180deg)" /></button>
        <button class="btn sm ghost icon" :title="$t('Forward')" @click="router.forward()"><Icon name="chevron" :size="16" /></button>
        <button class="btn sm ghost icon" :title="$t('Up')" :disabled="!path" @click="go(parent)"><Icon name="up" :size="16" /></button>
      </div>
      <div class="fx-path" @click.self="startPathEdit">
        <form v-if="editingPath" @submit.prevent="submitPath"><input v-model="pathText" @blur="editingPath = false" @keydown.esc="editingPath = false" /></form>
        <template v-else>
          <button class="crumb" @click="go('')"><Icon name="folder" :size="15" />{{ session.user?.username }}</button>
          <template v-for="c in crumbs" :key="c.path"><Icon name="chevron" :size="13" class="muted" /><button class="crumb" @click="go(c.path)">{{ c.name }}</button></template>
        </template>
      </div>
      <form class="file-search" @submit.prevent="search">
        <Icon name="search" :size="15" />
        <input v-model="query" type="search" :placeholder="$t('Search in this folder')" @input="!query && (results = null)" />
      </form>
      <div class="seg" role="group" :aria-label="$t('Layout')">
        <button :class="{ on: view === 'grid' }" :title="$t('Large icons')" @click="view = 'grid'"><Icon name="apps" :size="16" /></button>
        <button :class="{ on: view === 'list' }" :title="$t('Details')" @click="view = 'list'"><Icon name="list" :size="16" /></button>
        <button :class="{ on: view === 'compact' }" :title="$t('Small icons')" @click="view = 'compact'"><Icon name="menu" :size="16" /></button>
      </div>
    </div>

    <div class="fx-body">
      <!-- places -->
      <aside class="fx-side">
        <div class="fx-side-title">{{ $t('Places') }}</div>
        <button :class="{ on: !path }" @click="go('')"><Icon name="user" :size="15" />{{ $t('Home') }}</button>
        <template v-if="sites.length">
          <div class="fx-side-title">{{ $t('Websites') }}</div>
          <button v-for="d in sites" :key="d" :class="{ on: path === sitePath(d) || path.startsWith(sitePath(d) + '/') }" :title="sitePath(d)" @click="go(sitePath(d))"><Icon name="globe" :size="15" /><span>{{ d }}</span></button>
        </template>
        <template v-if="recent.filter((r) => r !== path).length">
          <div class="fx-side-title">{{ $t('Recent') }}</div>
          <button v-for="r in recent.filter((x) => x !== path).slice(0, 5)" :key="r" :title="r" @click="go(r)"><Icon name="history" :size="15" /><span>{{ r.split('/').pop() }}</span></button>
        </template>
      </aside>

      <!-- items -->
      <div
        ref="pane"
        class="fx-pane"
        :class="{ dropping }"
        tabindex="0"
        @click="clearSel"
        @contextmenu.prevent="paneMenu"
        @dragover.prevent="dropping = true"
        @dragleave.self="dropping = false"
        @drop.prevent="dropOn($event, null)"
      >
        <div v-if="uploads.length" class="uploads">
          <div v-for="(u, i) in uploads" :key="i" class="row small" style="justify-content: space-between">
            <span>{{ u.name }}</span>
            <span v-if="u.error" style="color: var(--bad)">{{ u.error }}</span>
            <span v-else class="muted">{{ u.pct }}%</span>
          </div>
        </div>
        <div v-if="error" class="note bad" style="margin: 14px">{{ error }}</div>

        <!-- search results -->
        <div v-if="results" class="table-wrap">
          <table>
            <thead><tr><th>{{ $t('Found') }}</th><th>{{ $t('Size') }}</th><th>{{ $t('Modified') }}</th></tr></thead>
            <tbody>
              <tr v-for="r in results" :key="r.path" class="fx-row" @dblclick="openResult(r)" @click="touch && openResult(r)">
                <td><span class="row" style="gap: 8px; flex-wrap: nowrap"><FileIcon :name="r.path" :dir="r.dir" :size="22" /><span>{{ r.path }}</span></span></td>
                <td class="muted small">{{ r.dir ? '' : bytes(r.size) }}</td>
                <td class="muted small">{{ date(r.mtime) }}</td>
              </tr>
            </tbody>
          </table>
          <div v-if="!results.length" class="empty">{{ $t('Nothing found.') }}</div>
          <div v-else-if="more" class="empty small">{{ $t('Showing the first results. Search inside a smaller folder to see more.') }}</div>
        </div>

        <!-- details -->
        <div v-else-if="view === 'list'" class="table-wrap">
          <table class="fx-table">
            <thead>
              <tr>
                <th class="sortable" @click="sortBy('name')">{{ $t('Name') }}<span v-if="sortKey === 'name'">{{ sortDesc ? ' ↓' : ' ↑' }}</span></th>
                <th class="sortable" @click="sortBy('mtime')">{{ $t('Modified') }}<span v-if="sortKey === 'mtime'">{{ sortDesc ? ' ↓' : ' ↑' }}</span></th>
                <th class="sortable" @click="sortBy('kind')">{{ $t('Type') }}<span v-if="sortKey === 'kind'">{{ sortDesc ? ' ↓' : ' ↑' }}</span></th>
                <th class="sortable" style="text-align: right" @click="sortBy('size')">{{ $t('Size') }}<span v-if="sortKey === 'size'">{{ sortDesc ? ' ↓' : ' ↑' }}</span></th>
                <th>{{ $t('Mode') }}</th>
              </tr>
            </thead>
            <tbody class="fx-items">
              <tr v-if="creating" class="fx-item on"><td colspan="5"><span class="row" style="gap: 10px; flex-wrap: nowrap"><FileIcon name="new" :dir="creating.dir" :size="24" />
                <input v-model="creating.value" class="fx-create" @keydown.enter.prevent="submitCreate" @keydown.esc="creating = null" @blur="submitCreate" /></span></td></tr>
              <tr
                v-for="it in shown"
                :key="it.name"
                class="fx-item fx-row"
                :class="{ on: sel.has(it.name), cut: clip?.mode === 'move' && clip.paths.includes(join(it.name)), over: dragOver === it.name }"
                draggable="true"
                @click.stop="click($event, it)"
                @dblclick="open(it)"
                @contextmenu.prevent.stop="itemMenu($event, it)"
                @dragstart="dragStart($event, it)"
                @dragover.prevent="it.dir && (dragOver = it.name)"
                @dragleave="dragOver = ''"
                @drop.prevent.stop="dropOn($event, it)"
              >
                <td>
                  <span class="row" style="gap: 10px; flex-wrap: nowrap">
                    <FileIcon :name="it.name" :dir="it.dir" :link="it.link" :site="it.dir && isSiteFolder(it.name)" :size="iconSize" />
                    <input v-if="renaming?.from === it.name" v-model="renaming.value" class="fx-rename" @click.stop @dblclick.stop @keydown.enter.prevent="submitRename" @keydown.esc="renaming = null" @blur="submitRename" />
                    <span v-else class="fx-name">{{ it.name }}</span>
                  </span>
                </td>
                <td class="muted small">{{ date(it.mtime) }}</td>
                <td class="muted small">{{ kindLabel(it) }}</td>
                <td class="muted small" style="text-align: right">{{ it.dir ? '' : bytes(it.size) }}</td>
                <td class="mono muted small">{{ it.mode }}</td>
              </tr>
            </tbody>
          </table>
        </div>

        <!-- large or small icons -->
        <div v-else class="fx-items" :class="view === 'grid' ? 'fx-grid' : 'fx-compact'" @click="clearSel">
          <div v-if="creating" class="fx-item on">
            <FileIcon name="new" :dir="creating.dir" :size="iconSize" />
            <input v-model="creating.value" class="fx-create" @keydown.enter.prevent="submitCreate" @keydown.esc="creating = null" @blur="submitCreate" />
          </div>
          <div
            v-for="it in shown"
            :key="it.name"
            class="fx-item"
            :class="{ on: sel.has(it.name), cut: clip?.mode === 'move' && clip.paths.includes(join(it.name)), over: dragOver === it.name }"
            :title="`${it.name}\n${kindLabel(it)}${it.dir ? '' : ' · ' + bytes(it.size)}\n${date(it.mtime)}`"
            draggable="true"
            @click.stop="click($event, it)"
            @dblclick="open(it)"
            @contextmenu.prevent.stop="itemMenu($event, it)"
            @dragstart="dragStart($event, it)"
            @dragover.prevent="it.dir && (dragOver = it.name)"
            @dragleave="dragOver = ''"
            @drop.prevent.stop="dropOn($event, it)"
          >
            <span v-if="thumb(it)" class="fx-thumb"><img :src="`/api/files/raw?path=${encodeURIComponent(join(it.name))}`" loading="lazy" alt="" draggable="false" /></span>
            <FileIcon v-else :name="it.name" :dir="it.dir" :link="it.link" :site="it.dir && isSiteFolder(it.name)" :open="dragOver === it.name" :size="iconSize" />
            <input v-if="renaming?.from === it.name" v-model="renaming.value" class="fx-rename" @click.stop @dblclick.stop @keydown.enter.prevent="submitRename" @keydown.esc="renaming = null" @blur="submitRename" />
            <span v-else class="fx-name">{{ it.name }}</span>
          </div>
        </div>

        <div v-if="!loading && !items.length && !error && !results && !creating" class="empty fx-empty">
          <Icon name="folder" :size="40" />
          <div>{{ $t('This folder is empty.') }}</div>
          <div class="muted small">{{ $t('Drop files here, or right-click to create something.') }}</div>
        </div>
        <div v-if="loading && !items.length" class="empty"><span class="spin" /></div>
      </div>
    </div>

    <!-- status bar -->
    <div class="fx-status small">
      <span>{{ $t('{0} items', [items.length]) }}</span>
      <span v-if="sel.size">· {{ $t('{0} selected', [sel.size]) }}<template v-if="selSize"> ({{ bytes(selSize) }})</template></span>
      <span v-if="clip" class="muted">· {{ $t(clip.mode === 'copy' ? '{0} to paste (copy)' : '{0} to paste (move)', [clip.paths.length]) }}
        <button class="btn sm ghost" style="height: 22px" @click="paste()">{{ $t('Paste here') }}</button></span>
      <span class="grow" />
      <span v-if="busy" class="row"><span class="spin" />{{ $t(busy) }}</span>
    </div>
  </div>

  <MediaViewer v-if="viewing" :dir="path" :names="viewing.names" :start="viewing.start" @close="viewing = null" @download="(n: string) => download({ name: n })" />
  <ArchiveBrowser v-if="browsing" :path="browsing" @close="browsing = null" @done="browsing = null; load()" />
  <ContextMenu v-if="menu" :x="menu.x" :y="menu.y" :items="menu.items" @close="menu = null" />

  <Modal v-if="zipping" :title="$t('Compress')" @close="zipping = null">
    <form id="zp" class="form" @submit.prevent="compress">
      <p class="muted" style="margin: 0">{{ $t('{0} item(s) into one archive, in this folder.', [zipping.names.length]) }}</p>
      <label class="field"><span>{{ $t('Archive name') }}</span>
        <div class="row" style="flex-wrap: nowrap"><input v-model="zipping.name" autofocus required maxlength="200" />
          <select v-model="zipping.format" style="width: 8rem"><option v-for="f in formats" :key="f" :value="f">.{{ f }}</option></select></div>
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

  <Modal v-if="props_" :title="props_.name" @close="props_ = null">
    <div class="row" style="gap: 16px; flex-wrap: nowrap; margin-bottom: 1rem">
      <FileIcon :name="props_.name" :dir="props_.dir" :link="props_.link" :size="64" />
      <div><b>{{ props_.name }}</b><div class="muted small">{{ kindLabel(props_) }}</div></div>
    </div>
    <table><tbody>
      <tr><td class="muted">{{ $t('Location') }}</td><td class="mono small">/home/{{ session.user?.username }}/{{ join(props_.name) }}</td></tr>
      <tr v-if="!props_.dir"><td class="muted">{{ $t('Size') }}</td><td>{{ bytes(props_.size) }} <span class="muted small">({{ props_.size?.toLocaleString() }} {{ $t('bytes') }})</span></td></tr>
      <tr><td class="muted">{{ $t('Modified') }}</td><td>{{ date(props_.mtime) }}</td></tr>
      <tr><td class="muted">{{ $t('Permissions') }}</td><td class="mono">{{ props_.mode }}</td></tr>
      <tr v-if="props_.link"><td class="muted">{{ $t('Link') }}</td><td>{{ $t('This is a shortcut to another place.') }}</td></tr>
    </tbody></table>
    <template #foot>
      <button class="btn" @click="perms = { name: props_.name, mode: (props_.mode || '644').padStart(3, '0') }; props_ = null">{{ $t('Permissions…') }}</button>
      <button class="btn primary" @click="props_ = null">{{ $t('Close') }}</button>
    </template>
  </Modal>

  <Modal v-if="editing" :title="editing.path" wide @close="editing = null">
    <div v-if="(editing as any).loading" class="empty"><span class="spin" /></div>
    <CodeEditor v-else-if="has('code')" v-model="editing.content" :name="editing.path" @save="save" />
    <textarea v-else v-model="editing.content" class="editor" wrap="soft" spellcheck="false" @keydown.ctrl.s.prevent="save" @keydown.meta.s.prevent="save" />
    <template #foot>
      <span class="muted small grow">{{ $t('Ctrl+S saves') }}</span>
      <button class="btn" @click="editing = null">{{ $t('Close') }}</button>
      <button class="btn primary" :disabled="editing.saving" @click="save"><span v-if="editing.saving" class="spin" />{{ $t('Save') }}</button>
    </template>
  </Modal>
</template>
