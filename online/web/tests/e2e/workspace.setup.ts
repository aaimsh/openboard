import { expect, test as setup } from '@playwright/test'
import { OWNER, PASSWORD, SETUP_TOKEN, WORKSPACE } from './people.ts'

setup('the workspace is set up', async ({ request }) => {
  const response = await request.post('/api/v1/setup', {
    data: { setup_token: SETUP_TOKEN, workspace_name: WORKSPACE, name: OWNER.name, email: OWNER.email, password: PASSWORD },
  })
  expect(response.status(), await response.text()).toBe(201)
})
