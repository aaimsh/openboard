import { describe, expect, it } from 'vitest'
import type { ImportSummary } from '../types/ImportSummary'
import { callRequest, importText, type Call } from './calls'
import { OWNER, uid, world } from './fixtures'
import { canImport } from './query'

describe('API tokens', () => {
  // ob-client's m7_tests: api_token_calls_ask_the_workspace_and_a_missing_expiry_means_never.
  it('are asked of the workspace, and a token that never expires says so with null', () => {
    const ws = uid(9)
    const cases: [Call, string, string, unknown][] = [
      [{ type: 'ApiTokens' }, 'GET', `/workspaces/${ws}/api-tokens`, undefined],
      [
        { type: 'MakeApiToken', name: 'Claude on my laptop', scope: 'write', expires_in_days: 90 },
        'POST',
        `/workspaces/${ws}/api-tokens`,
        { name: 'Claude on my laptop', scope: 'write', expires_in_days: 90 },
      ],
      // The server reads null as "never"; leaving it out would mean its default, 90 days.
      [
        { type: 'MakeApiToken', name: 'Reports', scope: 'read', expires_in_days: null },
        'POST',
        `/workspaces/${ws}/api-tokens`,
        { name: 'Reports', scope: 'read', expires_in_days: null },
      ],
      [{ type: 'RevokeApiToken', id: uid(5) }, 'DELETE', `/workspaces/${ws}/api-tokens/${uid(5)}`, undefined],
    ]
    for (const [call, method, path, body] of cases) {
      const req = callRequest(call, ws)
      expect([req.method, req.path, req.body], JSON.stringify(call)).toEqual([method, path, body])
    }
    const never = callRequest(cases[2]![0], ws).body as Record<string, unknown>
    expect(Object.hasOwn(never, 'expires_in_days')).toBe(true)
  })
})

describe('importing an OpenBoard file', () => {
  it('goes to the workspace with its mode and who sees new projects', () => {
    const file = { format: 'openboard', version: 8, projects: [] }
    const call: Call = { type: 'Import', mode: 'replace', visibility: 'private', file }
    expect(callRequest(call, uid(9))).toEqual({
      method: 'POST',
      path: `/workspaces/${uid(9)}/import?mode=replace&visibility=private`,
      body: file,
    })
    const merge: Call = { type: 'Import', mode: 'merge', visibility: 'open', file: {} }
    expect(callRequest(merge, uid(9)).path.endsWith('/import?mode=merge&visibility=open')).toBe(true)
    // Only the owner and admins import.
    const owner = world(OWNER)
    expect(canImport(owner)).toBe(true)
    owner.people[uid(OWNER)] = { ...owner.people[uid(OWNER)]!, role: 'admin' }
    expect(canImport(owner)).toBe(true)
    owner.people[uid(OWNER)] = { ...owner.people[uid(OWNER)]!, role: 'member' }
    expect(canImport(owner)).toBe(false)
    owner.people[uid(OWNER)] = { ...owner.people[uid(OWNER)]!, role: 'guest' }
    expect(canImport(owner)).toBe(false)
  })

  it('says in its summary what came in and what was left out', () => {
    const summary = (counts: Partial<ImportSummary>): ImportSummary => ({
      projects: 0,
      lanes: 0,
      labels: 0,
      modules: 0,
      tasks: 0,
      history: 0,
      pins: 0,
      skipped_cycles: 0,
      skipped_pins: 0,
      renumbered: 0,
      ...counts,
    })
    expect(importText(summary({ projects: 1, tasks: 12 }))).toBe('Imported 1 project and 12 work items.')
    expect(importText(summary({ projects: 5, tasks: 1, skipped_cycles: 3, skipped_pins: 1, renumbered: 2 }))).toBe(
      "Imported 5 projects and 1 work item. Cycles aren't part of OpenBoard Online: 3 were left out. " +
        '1 pin was left out. 2 work items got new numbers: theirs were taken.',
    )
    expect(importText(summary({ projects: 0, tasks: 0, skipped_cycles: 1, skipped_pins: 2, renumbered: 1 }))).toBe(
      "Imported 0 projects and 0 work items. Cycles aren't part of OpenBoard Online: 1 was left out. " +
        '2 pins were left out. 1 work item got a new number: its was taken.',
    )
  })
})
