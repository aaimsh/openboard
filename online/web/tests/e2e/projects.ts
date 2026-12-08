// Projects and their work items, made through the API for the tests that look at them.
import { compareAscii } from '../../src/lib/state/text.ts'
import type { ProjectBundle } from '../../src/lib/types/ProjectBundle.ts'
import type { TaskStatus } from '../../src/lib/types/TaskStatus.ts'
import { call, type Owner } from './owner.ts'

export type Made = { id: string; key: string }

export async function project(o: Owner, name: string, key: string, visibility = 'open'): Promise<Made> {
  return call<Made>(o, 'POST', `/workspaces/${o.ws}/projects`, { name, key, visibility })
}

/** A project's lane of each status. */
export async function lanes(o: Owner, p: Made): Promise<Record<TaskStatus, string>> {
  const bundle = await call<ProjectBundle>(o, 'GET', `/projects/${p.id}/snapshot`)
  return Object.fromEntries(bundle.lanes.map((l) => [l.status, l.id])) as Record<TaskStatus, string>
}

export async function task(o: Owner, p: Made, body: object): Promise<{ id: string }> {
  return call(o, 'POST', `/projects/${p.id}/tasks`, body)
}

/** The titles of the work items in each lane on the server, in board order, by lane name. */
export async function order(o: Owner, p: Made): Promise<Record<string, string[]>> {
  const bundle = await call<ProjectBundle>(o, 'GET', `/projects/${p.id}/snapshot`)
  const shown = bundle.tasks
    .filter((t) => t.archived_at === null)
    .sort((a, b) => compareAscii(a.position, b.position) || compareAscii(a.id, b.id))
  return Object.fromEntries(
    bundle.lanes.map((l) => [l.name, shown.filter((t) => t.lane_id === l.id).map((t) => t.title)]),
  )
}
