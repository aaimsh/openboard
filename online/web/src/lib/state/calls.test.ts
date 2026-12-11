import { describe, expect, it } from 'vitest'
import type { ImportSummary } from '../types/ImportSummary'
import { callRequest, importText, type Call } from './calls'
import { OWNER, uid, world } from './fixtures'
import { canImport } from './query'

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
