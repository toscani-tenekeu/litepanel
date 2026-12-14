// Branding: the name, logo, colour and help link an account sees (set by its admin or reseller).
import { createEffect, createRoot, on } from 'solid-js'
import { createMutable } from 'solid-js/store'
import { isDark } from './theme'

export interface Brand {
  name: string
  logo: string
  logo_dark: string
  favicon: string
  favicon_dark: string
  color: string
  help_url: string
}

const EMPTY: Brand = { name: '', logo: '', logo_dark: '', favicon: '', favicon_dark: '', color: '', help_url: '' }
export const brand = createMutable<Brand>({ ...EMPTY })

// The logo for the current theme: the dark one in dark mode when there is one.
// A custom name replaces the wordmark; the product's own name keeps the logo.
export const customName = () => (brand.name && brand.name.trim().toLowerCase() !== 'litepanel' ? brand.name : '')
export const brandLogo = () => (isDark() && brand.logo_dark) || brand.logo

// The browser tab icon follows the theme too; without one, the panel's own stays.
function applyFavicon() {
  const url = (isDark() && brand.favicon_dark) || brand.favicon
  let links = [...document.querySelectorAll<HTMLLinkElement>('link[rel~="icon"]')]
  if (!links.length) {
    const link = document.createElement('link')
    link.rel = 'icon'
    document.head.appendChild(link)
    links = [link]
  }
  // the page declares an SVG and a PNG icon: a custom one replaces both
  for (const link of links) {
    if (link.dataset.default === undefined) link.dataset.default = link.getAttribute('href') || ''
    link.href = url || link.dataset.default
    if (url) link.removeAttribute('type')
    else if (link.dataset.default.endsWith('.svg')) link.type = 'image/svg+xml'
    else if (link.dataset.default.endsWith('.png')) link.type = 'image/png'
  }
}
createRoot(() => createEffect(on(isDark, applyFavicon, { defer: true })))

const VARS = ['--mark', '--on-brand', '--brand', '--brand-hover', '--brand-active', '--logo-p', '--side', '--side-hover', '--side-active', '--side-text', '--side-muted', '--side-line']

// Light colours get dark text in the sidebar, dark ones white text.
export function isLight(hex: string) {
  const n = parseInt(hex.slice(1), 16)
  const [r, g, b] = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((c) => {
    const s = c / 255
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.45
}

export function applyBrand(b: Partial<Brand> | null | undefined) {
  Object.assign(brand, EMPTY, b || {})
  applyFavicon()
  const root = document.documentElement.style
  for (const v of VARS) root.removeProperty(v)
  const c = brand.color
  if (/^#[0-9a-f]{6}$/i.test(c)) {
    const light = isLight(c)
    root.setProperty('--brand', c)
    root.setProperty('--mark', c)
    root.setProperty('--on-brand', light ? '#161616' : '#ffffff')
    root.setProperty('--logo-p', c)
    root.setProperty('--brand-hover', `color-mix(in srgb, ${c} 85%, black)`)
    root.setProperty('--brand-active', `color-mix(in srgb, ${c} 65%, black)`)
    root.setProperty('--side', c)
    root.setProperty('--side-hover', `color-mix(in srgb, ${c} 82%, black)`)
    root.setProperty('--side-active', `color-mix(in srgb, ${c} 75%, black)`)
    root.setProperty('--side-text', light ? '#161616' : '#ffffff')
    root.setProperty('--side-muted', light ? '#393939' : `color-mix(in srgb, ${c} 25%, white)`)
    root.setProperty('--side-line', `color-mix(in srgb, ${c} 70%, ${light ? 'black' : 'white'})`)
  }
  document.title = brand.name || 'litePanel'
}
