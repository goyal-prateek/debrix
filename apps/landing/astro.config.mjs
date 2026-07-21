// @ts-check
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { defineConfig } from 'astro/config'
import vue from '@astrojs/vue'
import sitemap from '@astrojs/sitemap'
import node from '@astrojs/node'
import tailwindcss from '@tailwindcss/vite'

const root = path.dirname(fileURLToPath(import.meta.url))

// https://astro.build/config
export default defineConfig({
  // Required for canonical URLs + @astrojs/sitemap
  site: 'https://debrix.dev',
  trailingSlash: 'never',
  // Keep development-only toolbar links out of Lighthouse audits. The toolbar
  // is never shipped, but its shadow DOM is still inspected by Lighthouse.
  devToolbar: {
    enabled: false,
  },
  // Static pages by default; /api/waitlist opts out via prerender = false
  output: 'static',
  build: {
    // The landing has one compact stylesheet; inlining removes its render-blocking
    // round trip so the hero heading can paint within the mobile LCP budget.
    inlineStylesheets: 'always',
  },
  adapter: node({ mode: 'standalone' }),
  integrations: [vue(), sitemap()],
  vite: {
    plugins: [tailwindcss()],
    resolve: {
      alias: {
        '@': path.resolve(root, './src'),
      },
    },
  },
})
