// Builds the web interface: SolidJS compiled by vite-plugin-solid, one chunk per page.
// scripts/finish.ts then gzips the output (the Rust binary embeds the .gz files) and
// checks the size budget.
import { defineConfig, type Plugin } from 'vite'
import solid from 'vite-plugin-solid'

// The interface font is preloaded so the first paint uses it.
const preloadFont: Plugin = {
  name: 'lp-preload-font',
  apply: 'build',
  transformIndexHtml: {
    order: 'post',
    handler(html, ctx) {
      const font = Object.keys(ctx.bundle || {}).find((f) => /Archivo-Latin-[^/]+\.woff2$/.test(f))
      return font ? html.replace('</title>', `</title><link rel="preload" href="/${font}" as="font" type="font/woff2" crossorigin>`) : html
    },
  },
}

export default defineConfig({
  plugins: [solid(), preloadFont],
  build: {
    target: 'es2022',
    outDir: 'dist',
    emptyOutDir: true,
    assetsDir: '',
    modulePreload: { polyfill: false },
    reportCompressedSize: false,
    rollupOptions: {
      output: {
        entryFileNames: 'main-[hash].js',
        chunkFileNames: 'c-[hash].js',
        assetFileNames: (a) => (a.names?.[0]?.endsWith('.woff2') ? 'fonts/[name]-[hash][extname]' : '[name]-[hash][extname]'),
      },
    },
  },
  // `bun run dev` with a panel running on this machine (or LP_API=https://host:8899).
  server: {
    proxy: { '/api': { target: process.env.LP_API || 'https://localhost:8899', secure: false, ws: true } },
  },
})
