import { defineConfig, devices } from '@playwright/test'
import { SETUP_TOKEN } from './tests/e2e/people.ts'

// The browser tests run the web app as people get it: built (dist/), sent by a real ob-server on
// a new database (tests/e2e/server.mjs). `npm run build` first. Chromium always; Firefox and
// WebKit too with OB_E2E_EVERY_BROWSER=1 (CI), after `npx playwright install`.
const port = Number(process.env.OB_E2E_PORT ?? 8799)
const baseURL = `http://127.0.0.1:${port}`
const more = process.env.OB_E2E_EVERY_BROWSER
  ? [
      { name: 'firefox', use: { ...devices['Desktop Firefox'] }, dependencies: ['setup'] },
      { name: 'webkit', use: { ...devices['Desktop Safari'] }, dependencies: ['setup'] },
    ]
  : []

export default defineConfig({
  testDir: 'tests/e2e',
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: { baseURL, trace: 'off' },
  webServer: {
    command: 'node tests/e2e/server.mjs',
    url: `${baseURL}/readyz`,
    env: { OB_E2E_PORT: String(port), OB_E2E_SETUP_TOKEN: SETUP_TOKEN },
    timeout: 600_000,
    stdout: 'pipe',
    gracefulShutdown: { signal: 'SIGTERM', timeout: 5000 },
  },
  projects: [
    { name: 'setup', testMatch: /.*\.setup\.ts/ },
    { name: 'chromium', use: { ...devices['Desktop Chrome'] }, dependencies: ['setup'] },
    ...more,
  ],
})
