// File kinds by extension: the icon colour and what can open them.
export const KINDS: Record<string, { color: string; label: string }> = {
  folder: { color: '#f6b93b', label: 'Folder' },
  image: { color: '#8a3ffc', label: 'Image' },
  video: { color: '#d02670', label: 'Video' },
  audio: { color: '#ee5396', label: 'Audio' },
  code: { color: '#0f62fe', label: 'Code' },
  text: { color: '#6f6f6f', label: 'Text' },
  archive: { color: '#b28600', label: 'Archive' },
  disk: { color: '#007d79', label: 'Disk image' },
  pdf: { color: '#da1e28', label: 'PDF' },
  doc: { color: '#0043ce', label: 'Document' },
  sheet: { color: '#198038', label: 'Spreadsheet' },
  slides: { color: '#ff832b', label: 'Presentation' },
  font: { color: '#4589ff', label: 'Font' },
  exe: { color: '#393939', label: 'Program' },
  other: { color: '#8d8d8d', label: 'File' },
}

const BY_EXT: Record<string, string> = {}
const add = (kind: string, exts: string) => exts.split(' ').forEach((e) => (BY_EXT[e] = kind))
add('image', 'png jpg jpeg gif webp svg avif bmp ico tif tiff heic')
add('video', 'mp4 webm mkv mov avi m4v ogv mpg mpeg')
add('audio', 'mp3 wav ogg oga flac m4a aac opus')
add('code', 'js mjs cjs ts tsx jsx vue svelte php py rb go rs java kt c h cc cpp hpp cs sh bash zsh ps1 json yml yaml toml xml html htm css scss sass less sql ini conf cfg env lua pl r dart swift twig blade htaccess dockerfile makefile')
add('text', 'txt md markdown log csv tsv rst nfo')
add('archive', 'zip tar gz tgz bz2 tbz2 xz txz 7z rar zst lz')
add('disk', 'iso img dmg qcow2 vhd vhdx vmdk')
add('pdf', 'pdf')
add('doc', 'doc docx odt rtf pages')
add('sheet', 'xls xlsx ods numbers')
add('slides', 'ppt pptx odp key')
add('font', 'ttf otf woff woff2 eot')
add('exe', 'exe msi bin appimage deb rpm apk run')

export function kindOf(name: string): string {
  const n = name.toLowerCase()
  if (/\.tar\.(gz|bz2|xz|zst)$/.test(n)) return 'archive'
  if (n === '.htaccess' || n === 'dockerfile' || n === 'makefile') return 'code'
  const m = n.match(/\.([a-z0-9]+)$/)
  return (m && BY_EXT[m[1]]) || 'other'
}

/** Text the built-in editor can open. */
export const isText = (name: string) => ['code', 'text'].includes(kindOf(name)) || !/\.[a-z0-9]+$/i.test(name)
/** The file manager tool (from an addon) an archive or disk image needs. */
export function archiveTool(name: string): string | null {
  const n = name.toLowerCase()
  if (n.endsWith('.zip')) return 'zip'
  if (/\.(tar|tar\.gz|tgz|tar\.bz2|tbz2|tar\.xz|txz|gz)$/.test(n)) return 'tar'
  if (n.endsWith('.7z')) return '7z'
  if (n.endsWith('.rar')) return 'rar'
  if (/\.(iso|img)$/.test(n)) return 'disk'
  return null
}
export const isArchive = (name: string) => archiveTool(name) !== null
/** Shown by the media preview. */
export const isMedia = (name: string) => ['image', 'video', 'audio'].includes(kindOf(name)) || /\.pdf$/i.test(name)
