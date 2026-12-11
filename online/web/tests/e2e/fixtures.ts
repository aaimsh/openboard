// What the specs import instead of '@playwright/test': the same, but each test closes the browser
// contexts it opened (`signedIn` opens one per person). Playwright closes only its own: left open,
// their pages stayed signed in and live on the shared workspace for the rest of the run, each
// following every change, so late tests ran slow and the browser grew until it was killed.
import { test as base } from '@playwright/test'

export * from '@playwright/test'

export const test = base.extend<{ closeContexts: void }>({
  closeContexts: [
    async ({ browser }, use) => {
      const before = new Set(browser.contexts())
      await use()
      await Promise.all(
        browser
          .contexts()
          .filter((context) => !before.has(context))
          .map((context) => context.close()),
      )
    },
    { auto: true },
  ],
})
