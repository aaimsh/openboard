// What a page reports that it shouldn't: uncaught errors, errors on the console, and what its
// Content-Security-Policy blocks. Answers that aren't 2xx are expected where a test causes them
// (401 is how the server says nobody is signed in, 410 a used link), so those notes are named.
import type { Page } from '@playwright/test'

export async function watch(page: Page, statuses: number[] = [401]): Promise<string[]> {
  const status = `the server responded with a status of (${statuses.join('|')})\\b`
  const offline = 'net::ERR_INTERNET_DISCONNECTED'
  const expected = new RegExp(
    `^(Failed to load resource: (${status}|${offline})|WebSocket connection to '[^']*' failed: .*${offline}$)`,
  )
  const problems: string[] = []
  page.on('console', (message) => {
    if (message.type() === 'error' && !expected.test(message.text())) problems.push(`console: ${message.text()}`)
  })
  page.on('pageerror', (error) => problems.push(`error: ${error.message}`))
  await page.addInitScript(() => {
    document.addEventListener('securitypolicyviolation', (event) => {
      console.error(`CSP blocked ${event.blockedURI || 'inline'} (${event.violatedDirective})`)
    })
  })
  return problems
}
