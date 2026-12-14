// Official product logos (Simple Icons, CC0): one path each, drawn in the brand's colour.
// Only these are bundled. Aliases map the names addons and apps use to a logo.
import { createSignal } from 'solid-js'

// The logo data (~40 SVG paths) is its own file, loaded right after the page so the
// first download stays small; until then features show their coloured icon.
const [LOGOS, setLogos] = createSignal<Record<string, BrandLogo>>({})
import('./logos-data').then((m) => setLogos(m.LOGOS))

export interface BrandLogo {
  title: string
  hex: string
  path: string
}


const ALIAS: Record<string, string> = {
  node: 'nodedotjs', nodejs: 'nodedotjs', 'node.js': 'nodedotjs', mysql: 'mariadb', postgres: 'postgresql', pgsql: 'postgresql',
  mongo: 'mongodb', ssl: 'letsencrypt', vps: 'linuxcontainers', incus: 'linuxcontainers', lxc: 'linuxcontainers', bash: 'gnubash',
  shell: 'gnubash', terminal: 'gnubash', s3: 'backblaze',
}

export function logoFor(name?: string | null): BrandLogo | null {
  if (!name) return null
  const k = name.toLowerCase().replace(/[^a-z0-9.]/g, '')
  return LOGOS()[k] || LOGOS()[ALIAS[k]] || null
}
