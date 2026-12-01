// Branding: the name, logo, colour and help link an account sees (set by its admin or reseller).
import { reactive } from 'vue'

export interface Brand {
  name: string
  logo: string
  color: string
  help_url: string
}

export const brand = reactive<Brand>({ name: '', logo: '', color: '', help_url: '' })

const VARS = ['--on-brand', '--brand', '--brand-hover', '--brand-active', '--side', '--side-hover', '--side-active', '--side-text', '--side-muted', '--side-line']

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
  Object.assign(brand, { name: '', logo: '', color: '', help_url: '' }, b || {})
  const root = document.documentElement.style
  for (const v of VARS) root.removeProperty(v)
  const c = brand.color
  if (/^#[0-9a-f]{6}$/i.test(c)) {
    const light = isLight(c)
    root.setProperty('--brand', c)
    root.setProperty('--on-brand', light ? '#161616' : '#ffffff')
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
