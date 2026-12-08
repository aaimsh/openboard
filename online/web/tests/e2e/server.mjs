// Starts ob-server for the browser tests: a new database on the Postgres that DATABASE_URL names
// (scripts/pg-dev.sh here, a service in CI), the built web app, and the setup token the config
// passes in OB_E2E_SETUP_TOKEN. Uses OB_SERVER_BIN, or builds ob-server with cargo. Playwright
// stops it when the tests end.
import { execFileSync, spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const online = fileURLToPath(new URL('../../../', import.meta.url))
const dist = fileURLToPath(new URL('../../dist', import.meta.url))
const port = process.env.OB_E2E_PORT ?? '8799'
const setupToken = process.env.OB_E2E_SETUP_TOKEN ?? fail('OB_E2E_SETUP_TOKEN is not set')

/** @param {string} message @returns {never} */
function fail(message) {
  console.error(`tests/e2e/server.mjs: ${message}`)
  process.exit(1)
}

/** The ob-server binary cargo builds (it says where, whatever CARGO_TARGET_DIR is). */
function build() {
  const out = execFileSync(
    'cargo',
    ['build', '--locked', '-p', 'ob-server', '--bin', 'ob-server', '--message-format=json-render-diagnostics'],
    { cwd: online, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 256 * 1024 * 1024 },
  )
  for (const line of out.split('\n')) {
    if (!line.startsWith('{')) continue
    const message = JSON.parse(line)
    if (message.reason === 'compiler-artifact' && message.target?.name === 'ob-server' && message.executable) {
      return /** @type {string} */ (message.executable)
    }
  }
  return fail('cargo did not say where ob-server is')
}

const admin = process.env.DATABASE_URL
if (!admin) fail('DATABASE_URL is not set. In online/: eval "$(scripts/pg-dev.sh start)"')
if (!existsSync(`${dist}/index.html`)) fail('dist/index.html is missing. Run `npm run build` first.')
const binary = process.env.OB_SERVER_BIN || build()

// Named like the Rust tests' databases, so `scripts/pg-dev.sh clean` drops it too.
const name = `ob_test_e2e_${Date.now()}_${process.pid}`
execFileSync('psql', [admin, '-qc', `CREATE DATABASE ${name}`], { stdio: 'inherit' })
const url = new URL(admin)
url.pathname = `/${name}`

const server = spawn(binary, [], {
  stdio: 'inherit',
  env: {
    ...process.env,
    DATABASE_URL: url.toString(),
    OB_BIND: `127.0.0.1:${port}`,
    OB_WEB_DIR: dist,
    OB_SETUP_TOKEN: setupToken,
    RUST_LOG: process.env.RUST_LOG ?? 'warn',
  },
})
for (const signal of /** @type {const} */ (['SIGTERM', 'SIGINT'])) process.on(signal, () => server.kill('SIGTERM'))
server.on('exit', (code) => process.exit(code ?? 0))
