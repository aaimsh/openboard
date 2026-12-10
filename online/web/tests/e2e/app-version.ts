// The app's code reads the version the build writes into it (src/vite-env.d.ts): the server's, from
// ../Cargo.toml, as vite.config.ts reads it (an X-OB-Client the server doesn't take is refused).
// Tests that run that code under Node, not in a page, import this before it.
import { readFileSync } from 'node:fs'

const cargo = readFileSync(new URL('../../../Cargo.toml', import.meta.url), 'utf8')
const version = /\[workspace\.package\][^[]*?^version\s*=\s*"([^"]+)"/m.exec(cargo)?.[1]
if (!version) throw new Error('No [workspace.package] version in Cargo.toml')
;(globalThis as { __APP_VERSION__?: string }).__APP_VERSION__ = version
