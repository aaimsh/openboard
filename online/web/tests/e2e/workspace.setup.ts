// First-time setup through the page, on the new server tests/e2e/server.mjs starts: it makes the
// workspace and owner the other browser tests use.
import { expect, test as setup } from '@playwright/test'
import { OWNER, PASSWORD, SETUP_TOKEN, WORKSPACE } from './people.ts'
import { watch } from './watch.ts'

setup('a new server opens on setup, which makes the workspace and its owner', async ({ page }) => {
  const problems = await watch(page, [401, 403])
  await page.goto('/')
  await expect(page.getByRole('heading', { name: 'Set up OpenBoard Online' })).toBeVisible()
  await expect(page).toHaveURL('/setup')
  await expect(
    page.getByText('Runs once on a new server. The first account becomes the workspace owner.'),
  ).toBeVisible()

  // Until it is set up, sign-in offers setup.
  await page.getByRole('link', { name: 'Back to sign in' }).click()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await page.getByRole('link', { name: 'First-time setup' }).click()
  await expect(page).toHaveURL('/setup')

  await page.getByLabel('Setup token (from the server log)').fill('not the token')
  await page.getByLabel('Workspace name').fill(WORKSPACE)
  await page.getByLabel('Your name').fill(OWNER.name)
  await page.getByLabel('Email').fill(OWNER.email)
  await page.getByLabel('Password (at least 10 characters)').fill(PASSWORD)
  await page.getByRole('button', { name: 'Create workspace' }).click()
  await expect(page.getByRole('alert')).toHaveText(
    "The setup token is wrong. It is in the server's OB_SETUP_TOKEN setting.",
  )

  await page.getByLabel('Setup token (from the server log)').fill(` ${SETUP_TOKEN} `)
  await page.getByRole('button', { name: 'Create workspace' }).click()
  await expect(page.getByRole('heading', { name: 'Signed in' })).toBeVisible()
  await expect(page).toHaveURL('/w/acme')
  await expect(page.getByText(OWNER.name)).toBeVisible()
  await expect(page.getByText('Live', { exact: true })).toBeVisible()

  // Setup runs once.
  await page.goto('/setup')
  await expect(page.getByRole('heading', { name: 'This server is already set up' })).toBeVisible()
  await page.getByRole('link', { name: `Back to ${WORKSPACE}` }).click()
  await expect(page).toHaveURL('/w/acme')
  await expect(page.getByRole('heading', { name: 'Signed in' })).toBeVisible()
  expect(problems).toEqual([])
})
