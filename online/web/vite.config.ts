/// <reference types="vitest/config" />
import { readFileSync } from 'node:fs'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

// The web app's version is the server's: the workspace version in ../Cargo.toml. It goes out as
// X-OB-Client, so a page left open across a server update learns that it must reload.
const cargo = readFileSync(new URL('../Cargo.toml', import.meta.url), 'utf8')
const version = /\[workspace\.package\][^[]*?^version\s*=\s*"([^"]+)"/m.exec(cargo)?.[1]
if (!version) throw new Error('No [workspace.package] version in ../Cargo.toml')

// `npm run dev` sends the API, and the live connection, to a running ob-server.
const server = process.env.OB_DEV_SERVER ?? 'http://127.0.0.1:8787'

export default defineConfig({
  plugins: [svelte()],
  define: { __APP_VERSION__: JSON.stringify(version) },
  build: {
    // Fonts stay files: the Content-Security-Policy refuses fonts written into the page (data: URLs).
    assetsInlineLimit: (file) => (/\.woff2?$/.test(file) ? false : undefined),
    // Lezer (CodeMirror's parser) changes nothing outside itself when it loads, but its package
    // doesn't say so: without this, the page editor would carry it whole, using none of it.
    rolldownOptions: {
      treeshake: { moduleSideEffects: [{ test: /[\\/]node_modules[\\/]@lezer[\\/]/, sideEffects: false }] },
    },
  },
  server: { proxy: { '/api': { target: server, ws: true } } },
  test: { include: ['src/**/*.test.ts', 'scripts/**/*.test.ts'], environment: 'node' },
})
