// Two people's browsers stay in step with the server: what one changes shows in the other's at
// once, a project shows when access to it is given and goes when it is taken, and a browser that
// was offline catches up when it is back.
import { expect, test, type Page } from '@playwright/test'
import { call, owner } from './owner.ts'
import { OWNER } from './people.ts'
import { connection, join, signedIn } from './team.ts'

const projectList = (page: Page) => page.getByRole('list', { name: 'Projects' })

test('what one person changes shows in another’s browser at once', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const mine = await signedIn(browser, OWNER.email)
  const lina = await join(o, playwright, baseURL!, { name: 'Lina Live', email: 'lina.live@example.com' })
  const linas = await signedIn(browser, lina.email)

  const site = await call(o, 'POST', `/workspaces/${o.ws}/projects`, { name: 'Launch site' })
  for (const page of [mine, linas]) await expect(projectList(page).getByText('Launch site')).toBeVisible()
  await call(o, 'PATCH', `/projects/${site.id}`, { name: 'موقع الإطلاق' })
  for (const page of [mine, linas]) await expect(projectList(page).getByText('موقع الإطلاق')).toBeVisible()

  // A private project shows only once Lina is let in, and goes when they are taken out again.
  const secret = await call(o, 'POST', `/workspaces/${o.ws}/projects`, { name: 'Secret plans', visibility: 'private' })
  await expect(projectList(mine).getByText('Secret plans')).toBeVisible()
  await expect(projectList(linas).getByText('Secret plans')).toHaveCount(0)
  await call(o, 'PUT', `/projects/${secret.id}/members/${lina.id}`, { role: 'viewer' })
  await expect(projectList(linas).getByText('Secret plans')).toBeVisible()
  await call(o, 'DELETE', `/projects/${secret.id}/members/${lina.id}`)
  await expect(projectList(linas).getByText('Secret plans')).toHaveCount(0)
})

test('a browser that was offline catches up when it is back', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const nour = await join(o, playwright, baseURL!, { name: 'Nour Offline', email: 'nour.offline@example.com' })
  const nours = await signedIn(browser, nour.email)
  const away = await call(o, 'POST', `/workspaces/${o.ws}/projects`, { name: 'While away' })
  await expect(projectList(nours).getByText('While away')).toBeVisible()

  await nours.context().setOffline(true)
  await expect(connection(nours)).toHaveText(/(Offline|Connecting) · member/, { timeout: 45_000 })
  await call(o, 'PATCH', `/projects/${away.id}`, { name: 'Changed while away' })
  await nours.context().setOffline(false)
  await expect(connection(nours)).toHaveText(/Connected · member/, { timeout: 15_000 })
  await expect(projectList(nours).getByText('Changed while away')).toBeVisible()
})
