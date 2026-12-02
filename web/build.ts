// Builds the web interface with Bun: compiles .vue files, splits code per
// page, minifies, and writes gzipped copies that the Rust binary embeds.
import { parse, compileScript } from '@vue/compiler-sfc'
import { rmSync, mkdirSync, readdirSync, statSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { BunPlugin } from 'bun'

const out = 'dist'
const dev = process.argv.includes('--dev')

const vue: BunPlugin = {
  name: 'vue-sfc',
  setup(build) {
    build.onLoad({ filter: /\.vue$/ }, async ({ path }) => {
      const src = await Bun.file(path).text()
      const { descriptor, errors } = parse(src, { filename: path })
      if (errors.length) throw errors[0]
      if (!descriptor.scriptSetup) throw new Error(`${path}: use <script setup lang="ts">`)
      if (descriptor.styles.length) throw new Error(`${path}: put styles in src/style.css`)
      const id = Bun.hash(path).toString(16).slice(0, 8)
      const script = compileScript(descriptor, { id, inlineTemplate: true, isProd: !dev })
      return { contents: script.content, loader: 'ts' }
    })
  },
}

rmSync(out, { recursive: true, force: true })
mkdirSync(out)

const result = await Bun.build({
  entrypoints: ['src/main.ts'],
  outdir: out,
  target: 'browser',
  format: 'esm',
  splitting: true,
  minify: !dev,
  naming: { entry: '[name]-[hash].[ext]', chunk: 'c-[hash].[ext]', asset: '[name]-[hash].[ext]' },
  plugins: [vue],
  define: {
    'process.env.NODE_ENV': JSON.stringify(dev ? 'development' : 'production'),
    __VUE_OPTIONS_API__: 'false',
    __VUE_PROD_DEVTOOLS__: 'false',
    __VUE_PROD_HYDRATION_MISMATCH_DETAILS__: 'false',
  },
})
if (!result.success) {
  for (const l of result.logs) console.error(l)
  process.exit(1)
}

const entry = result.outputs.find((o) => o.kind === 'entry-point')!.path.split('/').pop()!
const css = result.outputs.filter((o) => o.path.endsWith('.css')).map((o) => o.path.split('/').pop()!)
// IBM Plex fonts (OFL, see fonts/OFL.txt): copied with a content hash in the name so they
// can be cached for good, and declared in index.html so the CSS bundler leaves them alone.
mkdirSync(join(out, 'fonts'))
const fontFiles: Record<string, string> = {}
for (const f of readdirSync('fonts').filter((f) => f.endsWith('.woff2'))) {
  const data = readFileSync(join('fonts', f))
  const name = f.replace('.woff2', `-${Bun.hash(data).toString(16).slice(0, 8)}.woff2`)
  writeFileSync(join(out, 'fonts', name), data)
  fontFiles[f] = `/fonts/${name}`
}
const face = (family: string, weight: string, file: string) =>
  `@font-face{font-family:'${family}';font-weight:${weight};font-display:swap;src:url(${fontFiles[file]}) format('woff2')}`
const fonts =
  face('IBM Plex Sans', '400', 'IBMPlexSans-Regular-Latin1.woff2') +
  face('IBM Plex Sans', '500 700', 'IBMPlexSans-SemiBold-Latin1.woff2') +
  face('IBM Plex Mono', '400', 'IBMPlexMono-Regular-Latin1.woff2')

// Icons (web/public): the SVG favicon, a 32px PNG and the 180px apple-touch-icon.
for (const f of readdirSync('public')) writeFileSync(join(out, f), readFileSync(join('public', f)))
writeFileSync(
  join(out, 'index.html'),
  `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">` +
    `<title>litePanel</title><link rel="icon" href="/favicon.svg" type="image/svg+xml"><link rel="icon" href="/favicon-32.png" type="image/png" sizes="32x32"><link rel="apple-touch-icon" href="/apple-touch-icon.png">` +
    `<link rel="preload" href="${fontFiles['IBMPlexSans-Regular-Latin1.woff2']}" as="font" type="font/woff2" crossorigin><style>${fonts}</style>` +
    css.map((c) => `<link rel="stylesheet" href="/${c}">`).join('') +
    `<link rel="modulepreload" href="/${entry}"></head><body><script>try{var t=localStorage.getItem('lp-theme');if(t)document.documentElement.dataset.theme=t}catch(e){}</script><div id="app"></div><script type="module" src="/${entry}"></script></body></html>`,
)

// The first page load needs index.html, the CSS, the entry and every chunk
// it imports statically. Lazy pages are not counted.
const initialFiles = new Set(['index.html', ...css])
const follow = (f: string) => {
  if (initialFiles.has(f)) return
  initialFiles.add(f)
  const code = readFileSync(join(out, f), 'utf8')
  for (const m of code.matchAll(/(?:^|[;}])\s*import\s*(?:[^"'()]*?from\s*)?["']\.\/([^"']+)["']/g)) follow(m[1])
}
follow(entry)

// Gzip everything at the highest level; the panel serves the .gz bytes as-is.
let initial = 0
let total = 0
const walk = (d: string): string[] =>
  readdirSync(d).flatMap((f) => (statSync(join(d, f)).isDirectory() ? walk(join(d, f)) : [join(d, f)]))
for (const f of walk(out)) {
  const gz = Bun.gzipSync(readFileSync(f), { level: 9 })
  writeFileSync(f + '.gz', gz)
  total += gz.length
  if (initialFiles.has(f.slice(out.length + 1))) initial += gz.length
}
console.log(`web: initial ${(initial / 1024).toFixed(1)} KB gz, total ${(total / 1024).toFixed(1)} KB gz`)
if (initial > 80 * 1024) {
  console.error('web: the initial download is over the 80 KB budget')
  process.exit(1)
}
