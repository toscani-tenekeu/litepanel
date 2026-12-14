import { batch, createEffect, createMemo, createSignal, For, lazy, Match, on, onCleanup, onMount, Show, Suspense, Switch } from 'solid-js'
import { createMutable } from 'solid-js/store'
import { useNavigate, useSearchParams } from '@solidjs/router'
import Icon from '../components/Icon'
import Modal from '../components/Modal'
import FileIcon from '../components/files/FileIcon'
import ContextMenu, { type MenuItem } from '../components/files/ContextMenu'
import { KINDS, kindOf, isText, archiveTool, isMedia } from '../components/files/kinds'
import { session, get, post, put, attempt, confirmAction, toast, bytes, date } from '../api'
import { t } from '../i18n'
// Tools from addons, loaded only when used.
const CodeEditor = lazy(() => import('../components/files/CodeEditor'))
const MediaViewer = lazy(() => import('../components/files/MediaViewer'))
const ArchiveBrowser = lazy(() => import('../components/files/ArchiveBrowser'))

type View = 'grid' | 'list' | 'compact'
type SortKey = 'name' | 'size' | 'mtime' | 'kind'
const store = (k: string, v?: string) => {
  try {
    if (v === undefined) return localStorage.getItem(k)
    localStorage.setItem(k, v)
  } catch {}
  return null
}
const BITS = [256, 128, 64, 32, 16, 8, 4, 2, 1]
const sitePath = (d: string) => `sites/${d}/public`
const clean = (p: string) => p.replace(/^\/+|\/+$/g, '').replace(/\/{2,}/g, '/')
const Spin = () => <div class="empty"><span class="spin" /></div>

// A file explorer like on a computer: click selects, double click opens, right click
// shows every action, keyboard shortcuts, three layouts.
export default function Files() {
  const navigate = useNavigate()
  const [query] = useSearchParams()
  const path = () => String(query.path || '')
  const [sel, setSel] = createSignal<Set<string>>(new Set())
  let anchor = ''
  // What to select once the next folder has opened (a search result).
  let pick: string | null = null
  let pane!: HTMLDivElement
  let fileInput!: HTMLInputElement
  const touch = window.matchMedia?.('(pointer: coarse)').matches
  const s = createMutable({
    items: [] as any[],
    loading: false,
    error: '',
    renaming: null as { from: string; value: string } | null,
    creating: null as { dir: boolean; value: string } | null,
    editing: null as { path: string; content: string; saving: boolean; loading?: boolean } | null,
    uploads: [] as { name: string; pct: number; error?: string }[],
    dropping: false,
    dragOver: '',
    clip: null as { mode: 'copy' | 'move'; paths: string[]; from: string } | null,
    busy: '',
    zipping: null as { names: string[]; name: string; format: string } | null,
    perms: null as { name: string; mode: string } | null,
    props: null as any,
    query: '',
    results: null as any[] | null,
    more: false,
    menu: null as { x: number; y: number; items: MenuItem[] } | null,
    editingPath: false,
    pathText: '',
    viewing: null as { names: string[]; start: string } | null,
    browsing: null as string | null,
    sites: [] as string[],
    recent: JSON.parse(store('lp-files-recent') || '[]') as string[],
    // Layout and sorting, remembered in this browser.
    view: ((store('lp-files-view') as View) || 'grid') as View,
    sortKey: ((store('lp-files-sort') as SortKey) || 'name') as SortKey,
    sortDesc: store('lp-files-desc') === '1',
  })
  createEffect(() => store('lp-files-view', s.view))
  createEffect(() => {
    store('lp-files-sort', s.sortKey)
    store('lp-files-desc', s.sortDesc ? '1' : '0')
  })

  // File tools this account has (from installed addons it is allowed to use).
  const has = (tool: string) => (session.file_tools || []).includes(tool)
  const canArchive = (name: string) => {
    const tool = archiveTool(name)
    return !!tool && has(tool)
  }
  const formats = () => [...(has('zip') ? ['zip'] : []), ...(has('tar') ? ['tar.gz', 'tar.xz'] : []), ...(has('7z') ? ['7z'] : [])]
  const thumb = (it: any) => s.view === 'grid' && has('media') && kindOf(it.name) === 'image' && (it.size || 0) < 8 * 1024 * 1024 && (it.size || 0) > 0

  function sortBy(k: SortKey) {
    if (s.sortKey === k) s.sortDesc = !s.sortDesc
    else batch(() => {
      s.sortKey = k
      s.sortDesc = k === 'mtime' || k === 'size'
    })
  }
  const shown = createMemo(() => {
    const k = s.sortKey
    const dir = s.sortDesc ? -1 : 1
    return [...s.items].sort((a, b) => {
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
  const isSiteFolder = (name: string) => path() === 'sites' || (path().startsWith('sites/') && path().split('/').length === 2 && name === 'public')
  function remember(p: string) {
    if (!p) return
    s.recent = [p, ...s.recent.filter((x) => x !== p)].slice(0, 6)
    store('lp-files-recent', JSON.stringify(s.recent))
  }
  const recent = () => s.recent.filter((x) => x !== path())
  async function loadSites() {
    try {
      const d = await get('/domains')
      s.sites = (Array.isArray(d) ? d : d.domains || []).filter((x: any) => x.kind !== 'alias').map((x: any) => x.name).sort()
    } catch {}
  }

  // ---- navigation ----
  const crumbs = () => {
    const parts = path().split('/').filter(Boolean)
    return parts.map((p, i) => ({ name: p, path: parts.slice(0, i + 1).join('/') }))
  }
  const join = (name: string) => (path() ? `${path()}/${name}` : name)
  const parent = () => path().split('/').slice(0, -1).join('/')

  async function load() {
    s.loading = true
    s.error = ''
    try {
      s.items = (await get(`/files?path=${encodeURIComponent(path())}`)).items
      const keep = new Set(s.items.map((i) => i.name))
      setSel(new Set([...sel()].filter((n) => keep.has(n))))
    } catch (e: any) {
      s.error = e.message
      s.items = []
    } finally {
      s.loading = false
    }
  }
  function go(p: string) {
    if (p === path()) return load()
    navigate(p ? `/files?path=${encodeURIComponent(p)}` : '/files')
  }
  createEffect(on(path, (p) => {
    setSel(new Set<string>(pick ? [pick] : []))
    pick = null
    s.results = null
    remember(p)
    load()
    queueMicrotask(() => pane?.focus())
  }))
  onMount(loadSites)

  function startPathEdit() {
    s.pathText = '/' + path()
    s.editingPath = true
    queueMicrotask(() => document.querySelector<HTMLInputElement>('.fx-path input')?.select())
  }
  function submitPath(e: Event) {
    e.preventDefault()
    s.editingPath = false
    go(clean(s.pathText))
  }

  // ---- selection ----
  function click(e: MouseEvent, it: any) {
    if (touch && !e.ctrlKey && !e.metaKey && !e.shiftKey && !sel().size) return open(it)
    const next = new Set(e.ctrlKey || e.metaKey ? sel() : [])
    if (e.shiftKey && anchor) {
      const names = shown().map((i) => i.name)
      const [a, b] = [names.indexOf(anchor), names.indexOf(it.name)].sort((x, y) => x - y)
      if (a >= 0) names.slice(a, b + 1).forEach((n) => next.add(n))
    } else if ((e.ctrlKey || e.metaKey) && next.has(it.name)) {
      next.delete(it.name)
    } else {
      next.add(it.name)
      anchor = it.name
    }
    setSel(next)
  }
  const clearSel = (e: MouseEvent) => e.target === e.currentTarget && setSel(new Set<string>())
  const selectAll = () => setSel(new Set(s.items.map((i) => i.name)))
  const selected = () => shown().filter((i) => sel().has(i.name))
  const selSize = () => selected().reduce((n, i) => n + (i.dir ? 0 : i.size || 0), 0)

  // ---- open ----
  function open(it: any) {
    if (it.dir) return go(join(it.name))
    if (isMedia(it.name) && has('media')) return showMedia(it)
    if (canArchive(it.name)) return (s.browsing = join(it.name))
    if (isText(it.name)) return edit(it)
    download(it)
  }
  function showMedia(it: any) {
    s.viewing = { names: shown().filter((i) => !i.dir && isMedia(i.name)).map((i) => i.name), start: it.name }
  }
  // The editor opens at once with a spinner, then fills in when the file has arrived.
  async function edit(it: any) {
    const p = join(it.name)
    s.editing = { path: p, content: '', saving: false, loading: true }
    try {
      const r = await get(`/files/read?path=${encodeURIComponent(p)}`)
      if (s.editing?.path === p) s.editing = { path: p, content: r.content, saving: false }
    } catch (e: any) {
      s.editing = null
      toast(e.message, 'error')
    }
  }
  async function save() {
    const ed = s.editing
    if (!ed || ed.loading) return
    ed.saving = true
    const okd = await attempt(() => put('/files/write', { path: ed.path, content: ed.content }), 'Saved')
    ed.saving = false
    if (okd) load()
  }
  function download(it: { name: string }) {
    window.location.href = `/api/files/download?path=${encodeURIComponent(join(it.name))}`
  }

  // ---- actions ----
  async function remove(names: string[]) {
    if (!names.length) return
    const what = names.length === 1 ? names[0] : t('{0} items', [names.length])
    if (!(await confirmAction('Delete', t('Delete {0}? Folders are deleted with everything inside. This cannot be undone.', [what]), 'Delete'))) return
    if (await attempt(() => post('/files/delete', { paths: names.map(join) }), 'Deleted')) {
      setSel(new Set<string>())
      load()
    }
  }
  function startRename(name?: string) {
    const n = name || [...sel()][0]
    if (!n) return
    s.renaming = { from: n, value: n }
    queueMicrotask(() => {
      const el = document.querySelector<HTMLInputElement>('.fx-rename')
      if (!el) return
      el.focus()
      const dot = n.lastIndexOf('.')
      el.setSelectionRange(0, dot > 0 ? dot : n.length)
    })
  }
  async function submitRename() {
    const r = s.renaming
    if (!r) return
    s.renaming = null
    const v = r.value.trim()
    if (!v || v === r.from) return
    if (v.includes('/')) return toast('Enter a name without /', 'error')
    if (await attempt(() => post('/files/rename', { from: join(r.from), to: join(v) }), 'Renamed')) {
      setSel(new Set([v]))
      load()
    }
  }
  function startCreate(dir: boolean) {
    s.creating = { dir, value: dir ? t('New folder') : 'new-file.txt' }
    queueMicrotask(() => document.querySelector<HTMLInputElement>('.fx-create')?.select())
  }
  async function submitCreate() {
    const c = s.creating
    if (!c) return
    s.creating = null
    const v = c.value.trim()
    if (!v) return
    if (v.includes('/')) return toast('Enter a name without /', 'error')
    if (await attempt(() => post('/files/new', { path: join(v), folder: c.dir }), c.dir ? 'Folder created' : 'File created')) {
      setSel(new Set([v]))
      load()
    }
  }
  function cut(mode: 'copy' | 'move', names = [...sel()]) {
    if (!names.length) return
    s.clip = { mode, paths: names.map(join), from: path() }
    toast(mode === 'copy' ? t('{0} item(s) copied', [names.length]) : t('{0} item(s) cut', [names.length]))
  }
  async function paste(into = path()) {
    const c = s.clip
    if (!c) return
    if (c.mode === 'move' && c.from === into) return toast('These items are already here', 'error')
    if (c.mode === 'move' && !(await confirmAction('Move here', t('Move {0} item(s) into {1}? Links and apps that use the old place stop working.', [c.paths.length, into || 'your home']), 'Move'))) return
    s.busy = c.mode === 'copy' ? 'Copying…' : 'Moving…'
    const okd = await attempt(() => post(c.mode === 'copy' ? '/files/copy' : '/files/move', { paths: [...c.paths], dest: into }), c.mode === 'copy' ? 'Copied' : 'Moved')
    s.busy = ''
    if (okd) {
      if (c.mode === 'move') s.clip = null
      load()
    }
  }
  function startZip(names = [...sel()]) {
    if (!names.length || !formats().length) return
    const base = names.length === 1 ? names[0].replace(/\.[^.]+$/, '') || names[0] : 'archive'
    s.zipping = { names, name: base, format: formats()[0] }
  }
  async function compress(e: Event) {
    e.preventDefault()
    const z = s.zipping
    if (!z) return
    const name = `${z.name.trim()}.${z.format}`
    if (!z.name.trim() || name.includes('/')) return toast('Enter a name without /', 'error')
    s.busy = 'Compressing…'
    s.zipping = null
    const okd = await attempt(() => post('/files/compress', { dir: path(), names: [...z.names], name }), `${name} created`)
    s.busy = ''
    if (okd) load()
  }
  async function extract(it: any) {
    if (!(await confirmAction('Extract', t('Extract {0} into a new folder next to it? It uses disk space.', [it.name]), 'Extract'))) return
    s.busy = 'Extracting…'
    try {
      const r = await post('/files/extract', { path: join(it.name) })
      toast(t('Extracted to {0}', [r.into]))
      load()
    } catch (e: any) {
      toast(e.message, 'error')
    } finally {
      s.busy = ''
    }
  }
  const openPerms = (it: any) => (s.perms = { name: it.name, mode: (it.mode || '644').padStart(3, '0') })
  const permNum = () => parseInt(s.perms?.mode || '0', 8) || 0
  function flip(b: number) {
    if (s.perms) s.perms.mode = (permNum() ^ b).toString(8).padStart(3, '0')
  }
  async function savePerms(e: Event) {
    e.preventDefault()
    const p = s.perms
    if (!p || !/^[0-7]{3,4}$/.test(p.mode)) return toast('Use three digits from 0 to 7, like 644', 'error')
    if (/[2367]$/.test(p.mode) && !(await confirmAction('Permissions', t('With {0} anyone on the server can change {1}. Use 644 for files or 755 for folders unless you really need this.', [p.mode, p.name]), 'Use anyway', true))) return
    if (await attempt(() => post('/files/chmod', { path: join(p.name), mode: p.mode }), 'Permissions saved')) {
      s.perms = null
      load()
    }
  }

  // ---- search ----
  async function search(e: Event) {
    e.preventDefault()
    const q = s.query.trim()
    if (!q) return (s.results = null)
    s.busy = 'Searching…'
    try {
      const r = await get(`/files/search?path=${encodeURIComponent(path())}&q=${encodeURIComponent(q)}`)
      s.results = r.items
      s.more = r.more
    } catch (e: any) {
      toast(e.message, 'error')
    } finally {
      s.busy = ''
    }
  }
  function openResult(r: any) {
    const dir = r.path.split('/').slice(0, -1).join('/')
    s.results = null
    s.query = ''
    if (r.dir) return go(r.path)
    const name = r.path.split('/').pop()
    if (dir === path()) return setSel(new Set([name]))
    pick = name
    go(dir)
  }

  // ---- upload (button, drop from the computer) ----
  function uploadOne(file: File, overwrite = false): Promise<void> {
    s.uploads.push({ name: file.name, pct: 0 })
    const entry = s.uploads[s.uploads.length - 1]
    return new Promise((resolve) => {
      const x = new XMLHttpRequest()
      x.open('POST', `/api/files/upload?dir=${encodeURIComponent(path())}&name=${encodeURIComponent(file.name)}&overwrite=${overwrite}`)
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
    const existing = new Set(s.items.map((i) => i.name))
    const clash = list.filter((f) => existing.has(f.name))
    let overwrite = false
    if (clash.length && !(overwrite = await confirmAction('Replace files', `${clash.map((f) => f.name).join(', ')} already exist${clash.length === 1 ? 's' : ''}. Replace?`, 'Replace'))) return
    for (const f of list) await uploadOne(f, overwrite)
    if (!s.uploads.some((u) => u.error)) {
      toast(list.length === 1 ? 'Uploaded' : t('{0} files uploaded', [list.length]))
      setTimeout(() => (s.uploads = s.uploads.filter((u) => u.error)), 1500)
    }
    load()
  }

  // ---- drag items onto a folder to move them; drop files from the computer to upload ----
  function dragStart(e: DragEvent, it: any) {
    if (!sel().has(it.name)) setSel(new Set([it.name]))
    e.dataTransfer?.setData('application/x-lp-files', JSON.stringify([...sel()].map(join)))
    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move'
  }
  async function dropOn(e: DragEvent, it: any | null) {
    e.preventDefault()
    s.dropping = false
    s.dragOver = ''
    const inner = e.dataTransfer?.getData('application/x-lp-files')
    if (inner) {
      if (!it?.dir) return
      const paths: string[] = JSON.parse(inner)
      const dest = join(it.name)
      if (paths.includes(dest)) return
      if (!(await confirmAction('Move', t('Move {0} item(s) into {1}?', [paths.length, it.name]), 'Move'))) return
      if (await attempt(() => post('/files/move', { paths, dest }), 'Moved')) load()
      return
    }
    if (e.dataTransfer?.files?.length) uploadFiles(e.dataTransfer.files)
  }

  // ---- right-click menus ----
  function itemMenu(e: MouseEvent, it: any) {
    e.preventDefault()
    e.stopPropagation()
    if (!sel().has(it.name)) {
      setSel(new Set([it.name]))
      anchor = it.name
    }
    const zip = formats().length
    const list: MenuItem[] = sel().size > 1
      ? [
          { label: 'Copy', icon: 'copy', keys: 'Ctrl+C', run: () => cut('copy') },
          { label: 'Cut', icon: 'cut', keys: 'Ctrl+X', run: () => cut('move') },
          ...(zip ? [{ label: 'Compress…', icon: 'archive', run: () => startZip() }] : []),
          { sep: true },
          { label: 'Delete', icon: 'trash', keys: 'Del', danger: true, run: () => remove([...sel()]) },
        ]
      : [
          ...(it.dir
            ? [{ label: 'Open', icon: 'folder', keys: 'Enter', run: () => open(it) }]
            : [
                ...(isMedia(it.name) && has('media') ? [{ label: 'Preview', icon: 'play', keys: 'Enter', run: () => showMedia(it) }] : []),
                ...(canArchive(it.name) ? [{ label: 'Browse contents', icon: 'archive', keys: 'Enter', run: () => (s.browsing = join(it.name)) }] : []),
                ...(isText(it.name) ? [{ label: has('code') ? 'Open in the code editor' : 'Edit', icon: 'edit', run: () => edit(it) }] : []),
                { label: 'Download', icon: 'download', run: () => download(it) },
              ]),
          ...(it.dir && s.clip ? [{ label: 'Paste into this folder', icon: 'paste', run: () => paste(join(it.name)) }] : []),
          ...(!it.dir && canArchive(it.name) ? [{ label: 'Extract here', icon: 'unarchive', run: () => extract(it) }] : []),
          { sep: true },
          { label: 'Copy', icon: 'copy', keys: 'Ctrl+C', run: () => cut('copy') },
          { label: 'Cut', icon: 'cut', keys: 'Ctrl+X', run: () => cut('move') },
          { label: 'Rename', icon: 'edit', keys: 'F2', run: () => startRename(it.name) },
          ...(zip ? [{ label: 'Compress…', icon: 'archive', run: () => startZip([it.name]) }] : []),
          { label: 'Permissions…', icon: 'key', run: () => openPerms(it) },
          { label: 'Properties', icon: 'list', run: () => (s.props = it) },
          { sep: true },
          { label: 'Delete', icon: 'trash', keys: 'Del', danger: true, run: () => remove([it.name]) },
        ]
    s.menu = { x: e.clientX, y: e.clientY, items: list }
  }
  function paneMenu(e: MouseEvent) {
    e.preventDefault()
    if ((e.target as HTMLElement).closest('.fx-item')) return
    setSel(new Set<string>())
    const v = s.view
    s.menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: 'New folder', icon: 'folder', keys: 'Ctrl+Shift+N', run: () => startCreate(true) },
        { label: 'New file', icon: 'file', run: () => startCreate(false) },
        { label: 'Upload files…', icon: 'upload', run: () => fileInput.click() },
        { sep: true },
        { label: s.clip ? t('Paste ({0})', [s.clip.paths.length]) : 'Paste', icon: 'paste', keys: 'Ctrl+V', disabled: !s.clip, run: () => paste() },
        { label: 'Select all', icon: 'check', keys: 'Ctrl+A', run: selectAll },
        { sep: true },
        { label: 'Large icons', icon: v === 'grid' ? 'check' : undefined, run: () => (s.view = 'grid') },
        { label: 'Details', icon: v === 'list' ? 'check' : undefined, run: () => (s.view = 'list') },
        { label: 'Small icons', icon: v === 'compact' ? 'check' : undefined, run: () => (s.view = 'compact') },
        { sep: true },
        { label: 'Refresh', icon: 'refresh', keys: 'F5', run: load },
      ],
    }
  }

  // ---- keyboard ----
  function cols() {
    if (s.view === 'list') return 1
    const grid = pane?.querySelector<HTMLElement>('.fx-items')
    const first = grid?.querySelector<HTMLElement>('.fx-item')
    if (!grid || !first) return 1
    return Math.max(1, Math.round(grid.clientWidth / first.offsetWidth))
  }
  function moveSel(step: number, extend: boolean) {
    const names = shown().map((i) => i.name)
    if (!names.length) return
    const cur = names.indexOf([...sel()].pop() || '')
    const next = cur < 0 ? 0 : Math.max(0, Math.min(names.length - 1, cur + step))
    const n = new Set(extend ? sel() : [])
    n.add(names[next])
    setSel(n)
    if (!extend) anchor = names[next]
    queueMicrotask(() => pane?.querySelector('.fx-item.on:last-of-type, .fx-item.on')?.scrollIntoView({ block: 'nearest' }))
  }
  function onKey(e: KeyboardEvent) {
    if (s.renaming || s.creating || s.editingPath || s.menu || s.viewing || s.browsing || s.editing) return
    if ((e.target as HTMLElement).closest('input, textarea, select')) return
    const ctrl = e.ctrlKey || e.metaKey
    const k = e.key.toLowerCase()
    const one = selected().length === 1 ? selected()[0] : null
    if (e.key === 'Enter' && one) open(one)
    else if (e.key === 'Delete') remove([...sel()])
    else if (e.key === 'F2' && one) startRename(one.name)
    else if (e.key === 'Backspace' && path()) go(parent())
    else if (e.key === 'F5') load()
    else if (e.key === 'Escape') setSel(new Set<string>())
    else if (ctrl && k === 'a') selectAll()
    else if (ctrl && k === 'c') cut('copy')
    else if (ctrl && k === 'x') cut('move')
    else if (ctrl && k === 'v') paste()
    else if (ctrl && e.shiftKey && k === 'n') startCreate(true)
    else if (e.key === 'ArrowDown') moveSel(cols(), e.shiftKey)
    else if (e.key === 'ArrowUp') moveSel(-cols(), e.shiftKey)
    else if (e.key === 'ArrowRight' && s.view !== 'list') moveSel(1, e.shiftKey)
    else if (e.key === 'ArrowLeft' && s.view !== 'list') moveSel(-1, e.shiftKey)
    else return
    e.preventDefault()
  }
  onMount(() => window.addEventListener('keydown', onKey))
  onCleanup(() => window.removeEventListener('keydown', onKey))

  const kindLabel = (it: any) => t(KINDS[it.dir ? 'folder' : kindOf(it.name)]?.label || 'File')
  const iconSize = () => (s.view === 'grid' ? 56 : s.view === 'compact' ? 22 : 24)

  // ---- pieces shared by the layouts ----
  const itemClass = (it: any) => ({ on: sel().has(it.name), cut: s.clip?.mode === 'move' && s.clip.paths.includes(join(it.name)), over: s.dragOver === it.name })
  const itemEvents = (it: any) => ({
    draggable: true,
    onClick: (e: MouseEvent) => {
      e.stopPropagation()
      click(e, it)
    },
    onDblClick: () => open(it),
    onContextMenu: (e: MouseEvent) => itemMenu(e, it),
    onDragStart: (e: DragEvent) => dragStart(e, it),
    onDragOver: (e: DragEvent) => {
      e.preventDefault()
      if (it.dir) s.dragOver = it.name
    },
    onDragLeave: () => (s.dragOver = ''),
    onDrop: (e: DragEvent) => {
      e.stopPropagation()
      dropOn(e, it)
    },
  })
  const NameOrRename = (p: { it: any }) => (
    <Show when={s.renaming?.from === p.it.name} fallback={<span class="fx-name">{p.it.name}</span>}>
      <input
        value={s.renaming!.value}
        onInput={(e) => s.renaming && (s.renaming.value = e.currentTarget.value)}
        class="fx-rename"
        onClick={(e) => e.stopPropagation()}
        onDblClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault()
            submitRename()
          } else if (e.key === 'Escape') s.renaming = null
        }}
        onBlur={submitRename}
      />
    </Show>
  )
  const CreateInput = () => (
    <input
      value={s.creating!.value}
      onInput={(e) => s.creating && (s.creating.value = e.currentTarget.value)}
      class="fx-create"
      onKeyDown={(e) => {
        if (e.key === 'Enter') {
          e.preventDefault()
          submitCreate()
        } else if (e.key === 'Escape') s.creating = null
      }}
      onBlur={submitCreate}
    />
  )
  const SortHead = (p: { k: SortKey; label: string; class?: string }) => (
    <th class={`sortable ${p.class || ''}`} onClick={() => sortBy(p.k)}>{t(p.label)}<Show when={s.sortKey === p.k}><span>{s.sortDesc ? ' ↓' : ' ↑'}</span></Show></th>
  )
  const seg = (v: View, label: string, icon: string) => (
    <button classList={{ on: s.view === v }} title={t(label)} onClick={() => (s.view = v)}><Icon name={icon} size={16} /></button>
  )

  return (
    <>
      <div class="page-head">
        <div><h1>{t('Files')}</h1><p>{t('Double-click to open, right-click for every action. Websites live in')} <code>sites/&lt;domain&gt;/public</code>.</p></div>
        <div class="row">
          <button class="btn" onClick={() => startCreate(true)}><Icon name="folder" />{t('New folder')}</button>
          <button class="btn primary" onClick={() => fileInput.click()}><Icon name="upload" />{t('Upload')}</button>
          <input ref={fileInput} type="file" multiple hidden onChange={(e) => { uploadFiles(e.currentTarget.files!); e.currentTarget.value = '' }} />
        </div>
      </div>

      <div class="card flush fx">
        {/* toolbar */}
        <div class="fx-bar">
          <div class="row fx-nav">
            <button class="btn sm ghost icon" title={t('Back')} onClick={() => history.back()}><Icon class="flip" name="chevron" size={16} /></button>
            <button class="btn sm ghost icon" title={t('Forward')} onClick={() => history.forward()}><Icon name="chevron" size={16} /></button>
            <button class="btn sm ghost icon" title={t('Up')} disabled={!path()} onClick={() => go(parent())}><Icon name="up" size={16} /></button>
          </div>
          <div class="fx-path" onClick={(e) => e.target === e.currentTarget && startPathEdit()}>
            <Show
              when={s.editingPath}
              fallback={<>
                <button class="crumb" onClick={() => go('')}><Icon name="folder" size={15} />{session.user?.username}</button>
                <For each={crumbs()}>{(c) => <><Icon name="chevron" size={13} class="muted" /><button class="crumb" onClick={() => go(c.path)}>{c.name}</button></>}</For>
              </>}
            >
              <form onSubmit={submitPath}>
                <input value={s.pathText} onInput={(e) => (s.pathText = e.currentTarget.value)} onBlur={() => (s.editingPath = false)} onKeyDown={(e) => e.key === 'Escape' && (s.editingPath = false)} />
              </form>
            </Show>
          </div>
          <form class="file-search" onSubmit={search}>
            <Icon name="search" size={15} />
            <input value={s.query} onInput={(e) => { s.query = e.currentTarget.value; if (!s.query) s.results = null }} type="search" placeholder={t('Search in this folder')} />
          </form>
          <div class="seg" role="group" aria-label={t('Layout')}>
            {seg('grid', 'Large icons', 'apps')}
            {seg('list', 'Details', 'list')}
            {seg('compact', 'Small icons', 'menu')}
          </div>
        </div>

        <div class="fx-body">
          {/* places */}
          <aside class="fx-side">
            <div class="fx-side-title">{t('Places')}</div>
            <button classList={{ on: !path() }} onClick={() => go('')}><Icon name="user" size={15} />{t('Home')}</button>
            <Show when={s.sites.length}>
              <div class="fx-side-title">{t('Websites')}</div>
              <For each={s.sites}>
                {(d) => <button classList={{ on: path() === sitePath(d) || path().startsWith(sitePath(d) + '/') }} title={sitePath(d)} onClick={() => go(sitePath(d))}><Icon name="globe" size={15} /><span>{d}</span></button>}
              </For>
            </Show>
            <Show when={recent().length}>
              <div class="fx-side-title">{t('Recent')}</div>
              <For each={recent().slice(0, 5)}>{(r) => <button title={r} onClick={() => go(r)}><Icon name="history" size={15} /><span>{r.split('/').pop()}</span></button>}</For>
            </Show>
          </aside>

          {/* items */}
          <div
            ref={pane}
            class="fx-pane"
            classList={{ dropping: s.dropping }}
            tabindex="0"
            onClick={clearSel}
            onContextMenu={paneMenu}
            onDragOver={(e) => { e.preventDefault(); s.dropping = true }}
            onDragLeave={(e) => e.target === e.currentTarget && (s.dropping = false)}
            onDrop={(e) => dropOn(e, null)}
          >
            <Show when={s.uploads.length}>
              <div class="uploads">
                <For each={s.uploads}>
                  {(u) => (
                    <div class="row small" style={{ 'justify-content': 'space-between' }}>
                      <span>{u.name}</span>
                      <Show when={u.error} fallback={<span class="muted">{u.pct}%</span>}><span class="c-bad">{u.error}</span></Show>
                    </div>
                  )}
                </For>
              </div>
            </Show>
            <Show when={s.error}><div class="note bad" style={{ margin: '14px' }}>{s.error}</div></Show>

            <Switch>
              {/* search results */}
              <Match when={s.results}>
                {(results) => (
                  <div class="table-wrap">
                    <table>
                      <thead><tr><th>{t('Found')}</th><th>{t('Size')}</th><th>{t('Modified')}</th></tr></thead>
                      <tbody>
                        <For each={results()}>
                          {(r) => (
                            <tr class="fx-row" onDblClick={() => openResult(r)} onClick={() => touch && openResult(r)}>
                              <td><span class="row gap-2 nowrap"><FileIcon name={r.path} dir={r.dir} size={22} /><span>{r.path}</span></span></td>
                              <td class="muted small">{r.dir ? '' : bytes(r.size)}</td>
                              <td class="muted small">{date(r.mtime)}</td>
                            </tr>
                          )}
                        </For>
                      </tbody>
                    </table>
                    <Show when={results().length} fallback={<div class="empty">{t('Nothing found.')}</div>}>
                      <Show when={s.more}><div class="empty small">{t('Showing the first results. Search inside a smaller folder to see more.')}</div></Show>
                    </Show>
                  </div>
                )}
              </Match>

              {/* details */}
              <Match when={s.view === 'list'}>
                <div class="table-wrap">
                  <table class="fx-table">
                    <thead>
                      <tr>
                        <SortHead k="name" label="Name" />
                        <SortHead k="mtime" label="Modified" />
                        <SortHead k="kind" label="Type" />
                        <SortHead k="size" label="Size" class="ta-r" />
                        <th>{t('Mode')}</th>
                      </tr>
                    </thead>
                    <tbody class="fx-items">
                      <Show when={s.creating}>
                        <tr class="fx-item on"><td colspan="5"><span class="row" style={{ gap: '10px', 'flex-wrap': 'nowrap' }}><FileIcon name="new" dir={s.creating!.dir} size={24} /><CreateInput /></span></td></tr>
                      </Show>
                      <For each={shown()}>
                        {(it) => (
                          <tr class="fx-item fx-row" classList={itemClass(it)} {...itemEvents(it)}>
                            <td>
                              <span class="row" style={{ gap: '10px', 'flex-wrap': 'nowrap' }}>
                                <FileIcon name={it.name} dir={it.dir} link={it.link} site={it.dir && isSiteFolder(it.name)} size={iconSize()} />
                                <NameOrRename it={it} />
                              </span>
                            </td>
                            <td class="muted small">{date(it.mtime)}</td>
                            <td class="muted small">{kindLabel(it)}</td>
                            <td class="muted small ta-r">{it.dir ? '' : bytes(it.size)}</td>
                            <td class="mono muted small">{it.mode}</td>
                          </tr>
                        )}
                      </For>
                    </tbody>
                  </table>
                </div>
              </Match>

              {/* large or small icons */}
              <Match when={true}>
                <div class={`fx-items ${s.view === 'grid' ? 'fx-grid' : 'fx-compact'}`} onClick={clearSel}>
                  <Show when={s.creating}>
                    <div class="fx-item on"><FileIcon name="new" dir={s.creating!.dir} size={iconSize()} /><CreateInput /></div>
                  </Show>
                  <For each={shown()}>
                    {(it) => (
                      <div class="fx-item" classList={itemClass(it)} title={`${it.name}\n${kindLabel(it)}${it.dir ? '' : ' · ' + bytes(it.size)}\n${date(it.mtime)}`} {...itemEvents(it)}>
                        <Show when={thumb(it)} fallback={<FileIcon name={it.name} dir={it.dir} link={it.link} site={it.dir && isSiteFolder(it.name)} open={s.dragOver === it.name} size={iconSize()} />}>
                          <span class="fx-thumb"><img src={`/api/files/raw?path=${encodeURIComponent(join(it.name))}`} loading="lazy" alt="" draggable={false} /></span>
                        </Show>
                        <NameOrRename it={it} />
                      </div>
                    )}
                  </For>
                </div>
              </Match>
            </Switch>

            <Show when={!s.loading && !s.items.length && !s.error && !s.results && !s.creating}>
              <div class="empty fx-empty">
                <Icon name="folder" size={40} />
                <div>{t('This folder is empty.')}</div>
                <div class="muted small">{t('Drop files here, or right-click to create something.')}</div>
              </div>
            </Show>
            <Show when={s.loading && !s.items.length}><Spin /></Show>
          </div>
        </div>

        {/* status bar */}
        <div class="fx-status small">
          <span>{t('{0} items', [s.items.length])}</span>
          <Show when={sel().size}><span>· {t('{0} selected', [sel().size])}<Show when={selSize()}> ({bytes(selSize())})</Show></span></Show>
          <Show when={s.clip}>
            {(c) => (
              <span class="muted">· {t(c().mode === 'copy' ? '{0} to paste (copy)' : '{0} to paste (move)', [c().paths.length])}{' '}
                <button class="btn sm ghost" style={{ height: '22px' }} onClick={() => paste()}>{t('Paste here')}</button></span>
            )}
          </Show>
          <span class="grow" />
          <Show when={s.busy}><span class="row"><span class="spin" />{t(s.busy)}</span></Show>
        </div>
      </div>

      <Show when={s.viewing}>
        {(v) => <Suspense><MediaViewer dir={path()} names={v().names} start={v().start} onClose={() => (s.viewing = null)} onDownload={(n) => download({ name: n })} /></Suspense>}
      </Show>
      <Show when={s.browsing}>
        {(b) => <Suspense><ArchiveBrowser path={b()} onClose={() => (s.browsing = null)} onDone={() => { s.browsing = null; load() }} /></Suspense>}
      </Show>
      <Show when={s.menu}>{(m) => <ContextMenu x={m().x} y={m().y} items={m().items} onClose={() => (s.menu = null)} />}</Show>

      <Show when={s.zipping}>
        {(z) => (
          <Modal title={t('Compress')} onClose={() => (s.zipping = null)} foot={<>
            <button class="btn" onClick={() => (s.zipping = null)}>{t('Cancel')}</button>
            <button class="btn primary" form="zp">{t('Compress')}</button>
          </>}>
            <form id="zp" class="form" onSubmit={compress}>
              <p class="muted m0">{t('{0} item(s) into one archive, in this folder.', [z().names.length])}</p>
              <label class="field"><span>{t('Archive name')}</span>
                <div class="row nowrap">
                  <input value={z().name} onInput={(e) => (z().name = e.currentTarget.value)} autofocus required maxlength="200" />
                  <select onChange={(e) => (z().format = e.currentTarget.value)} style={{ width: '8rem' }}><For each={formats()}>{(f) => <option value={f} selected={z().format === f}>.{f}</option>}</For></select>
                </div>
              </label>
            </form>
          </Modal>
        )}
      </Show>

      <Show when={s.perms}>
        {(p) => (
          <Modal title={t('Permissions of {0}', [p().name])} onClose={() => (s.perms = null)} foot={<>
            <button class="btn" onClick={() => (s.perms = null)}>{t('Cancel')}</button>
            <button class="btn primary" form="pm">{t('Save')}</button>
          </>}>
            <form id="pm" class="form" onSubmit={savePerms}>
              <table class="perm-grid">
                <thead><tr><th /><th>{t('Read')}</th><th>{t('Write')}</th><th>{t('Run')}</th></tr></thead>
                <tbody>
                  <For each={['Owner', 'Group', 'Others']}>
                    {(who, w) => (
                      <tr>
                        <td>{t(who)}</td>
                        <For each={[0, 1, 2]}>{(k) => <td><input type="checkbox" checked={(permNum() & BITS[w() * 3 + k]) !== 0} onChange={() => flip(BITS[w() * 3 + k])} /></td>}</For>
                      </tr>
                    )}
                  </For>
                </tbody>
              </table>
              <label class="field"><span>{t('As a number')}</span><input value={p().mode} onInput={(e) => (p().mode = e.currentTarget.value)} class="mono" maxlength="4" style={{ 'max-width': '8rem' }} />
                <small>{t('Usually 644 for files and 755 for folders.')}</small></label>
            </form>
          </Modal>
        )}
      </Show>

      <Show when={s.props}>
        {(it) => (
          <Modal title={it().name} onClose={() => (s.props = null)} foot={<>
            <button class="btn" onClick={() => { openPerms(it()); s.props = null }}>{t('Permissions…')}</button>
            <button class="btn primary" onClick={() => (s.props = null)}>{t('Close')}</button>
          </>}>
            <div class="row gap-4 nowrap mb-4">
              <FileIcon name={it().name} dir={it().dir} link={it().link} size={64} />
              <div><b>{it().name}</b><div class="muted small">{kindLabel(it())}</div></div>
            </div>
            <table><tbody>
              <tr><td class="muted">{t('Location')}</td><td class="mono small">/home/{session.user?.username}/{join(it().name)}</td></tr>
              <Show when={!it().dir}><tr><td class="muted">{t('Size')}</td><td>{bytes(it().size)} <span class="muted small">({it().size?.toLocaleString()} {t('bytes')})</span></td></tr></Show>
              <tr><td class="muted">{t('Modified')}</td><td>{date(it().mtime)}</td></tr>
              <tr><td class="muted">{t('Permissions')}</td><td class="mono">{it().mode}</td></tr>
              <Show when={it().link}><tr><td class="muted">{t('Link')}</td><td>{t('This is a shortcut to another place.')}</td></tr></Show>
            </tbody></table>
          </Modal>
        )}
      </Show>

      <Show when={s.editing}>
        {(ed) => (
          <Modal title={ed().path} wide onClose={() => (s.editing = null)} foot={<>
            <span class="muted small grow">{t('Ctrl+S saves')}</span>
            <button class="btn" onClick={() => (s.editing = null)}>{t('Close')}</button>
            <button class="btn primary" disabled={ed().saving} onClick={save}><Show when={ed().saving}><span class="spin" /></Show>{t('Save')}</button>
          </>}>
            <Switch>
              <Match when={ed().loading}><Spin /></Match>
              <Match when={has('code')}>
                <Suspense fallback={<Spin />}><CodeEditor name={ed().path} value={ed().content} onChange={(v) => (ed().content = v)} onSave={save} /></Suspense>
              </Match>
              <Match when={true}>
                <textarea
                  value={ed().content}
                  onInput={(e) => (ed().content = e.currentTarget.value)}
                  class="editor"
                  wrap="soft"
                  spellcheck={false}
                  onKeyDown={(e) => {
                    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
                      e.preventDefault()
                      save()
                    }
                  }}
                />
              </Match>
            </Switch>
          </Modal>
        )}
      </Show>
    </>
  )
}
