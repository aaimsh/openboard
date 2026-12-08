// The workspace owner, through the API: what the tests need set up that isn't what they test.
import { expect, type APIRequestContext, type PlaywrightWorkerArgs } from '@playwright/test'
import { OWNER, PASSWORD } from './people.ts'

export type Owner = { api: APIRequestContext; ws: string }

export async function owner(playwright: PlaywrightWorkerArgs['playwright'], baseURL: string): Promise<Owner> {
  const anon = await playwright.request.newContext({ baseURL })
  const signed = await anon.post('/api/v1/auth/login', {
    data: { email: OWNER.email, password: PASSWORD, device: 'browser tests', cookie: false },
  })
  expect(signed.ok(), await signed.text()).toBe(true)
  const { token, workspaces } = (await signed.json()) as { token: string; workspaces: { id: string }[] }
  await anon.dispose()
  const api = await playwright.request.newContext({ baseURL, extraHTTPHeaders: { authorization: `Bearer ${token}` } })
  return { api, ws: workspaces[0]!.id }
}

export async function call<T = { id: string }>(o: Owner, method: string, path: string, data?: object): Promise<T> {
  const response = await o.api.fetch(`/api/v1${path}`, { method, data })
  expect(response.ok(), `${method} ${path}: ${await response.text()}`).toBe(true)
  return (response.status() === 204 ? undefined : await response.json()) as T
}
