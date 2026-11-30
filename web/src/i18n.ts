// Translations. English is the source: t('Text') returns the French for 'Text'
// when French is on, else the text itself. The French table is its own chunk,
// downloaded only by people who use French.

export const languages = { en: 'English', fr: 'Français' } as const
export type Lang = keyof typeof languages

// One loader per language other than English; each becomes its own chunk.
const loaders: Record<Exclude<Lang, 'en'>, () => Promise<{ default: Record<string, string> }>> = {
  fr: () => import('./locales/fr'),
}

const KEY = 'lp-lang'
let table: Record<string, string> = {}
let patterns: [RegExp, string][] = []

function pick(): Lang {
  try {
    const saved = localStorage.getItem(KEY)
    if (saved && saved in languages) return saved as Lang
  } catch {}
  const nav = (navigator.language || '').toLowerCase().slice(0, 2)
  return (nav in languages ? nav : 'en') as Lang
}

export const lang: Lang = pick()

export async function loadLanguage() {
  document.documentElement.lang = lang
  if (lang === 'en') return
  table = (await loaders[lang]()).default
  // Keys with {0}, {1}... also match server messages that carry values.
  buildPatterns()
}

// Only keys with enough fixed text (8 characters), longest first, so "{0} of {1}" can't swallow a sentence.
function buildPatterns() {
  patterns = Object.keys(table)
    .filter((k) => /\{\d\}/.test(k) && k.replace(/\{\d\}/g, '').trim().length >= 8)
    .sort((a, b) => b.length - a.length)
    .map((k) => {
      const re = k.replace(/[.*+?^$()|[\]\\{}]/g, '\\$&').replace(/\\\{(\d)\\\}/g, '([\\s\\S]+?)')
      return [new RegExp('^' + re + '$'), k] as [RegExp, string]
    })
}

const fill = (s: string, args: unknown[]) => s.replace(/\{(\d)\}/g, (_, i) => String(args[+i] ?? ''))

/** Translates interface text; {0}, {1}... are filled from args. */
export function t(text: string, args: unknown[] = []): string {
  if (text == null) return ''
  const s = String(text)
  const hit = table[s]
  if (hit !== undefined) return fill(hit, args)
  if (args.length) return fill(s, args)
  // Text that arrives already filled (server messages, toasts with values).
  for (const [re, key] of patterns) {
    const m = s.match(re)
    if (m) {
      const keyOrder = [...key.matchAll(/\{(\d)\}/g)].map((x) => +x[1])
      const vals: string[] = []
      // Values can be messages themselves; they are shorter, so this ends.
      keyOrder.forEach((n, i) => (vals[n] = t(m[i + 1])))
      return fill(table[key], vals)
    }
  }
  return s
}

/** Adds addon translations ({ fr: { "English": "Français" } }) without replacing the panel's own. */
export function learn(items: { translations?: Record<string, Record<string, string>> }[] | undefined) {
  if (lang === 'en' || !items) return
  for (const it of items) {
    const m = it?.translations?.[lang]
    if (m) for (const k in m) if (!(k in table)) table[k] = m[k]
  }
  buildPatterns()
}

/** Translates text that scripts print, one line at a time. */
export function tLines(text: string): string {
  if (lang === 'en' || !text) return text
  return String(text).split('\n').map((l) => {
    const lead = l.match(/^\s*/)![0]
    const core = l.trim()
    return core ? lead + t(core) : l
  }).join('\n')
}

export function setLanguage(l: Lang) {
  try {
    localStorage.setItem(KEY, l)
  } catch {}
  location.reload()
}

export const locale = () => (lang === 'fr' ? 'fr-FR' : undefined)
