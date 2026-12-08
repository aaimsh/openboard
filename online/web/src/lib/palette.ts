// Cmd-K: the commands that make sense where the page is, then (once something is typed) the
// projects, work items and modules the person can see, with the Mac app's search scoring and Arabic
// folding (M2's `palette.rs`, the prototype's palette).
import { ACTIONS, readiness, type Action, type ActionContext } from './actions'
import { fold } from './state/fold'
import { search, taskRef } from './state/query'
import type { ModuleRecord } from './types/ModuleRecord'
import type { ProjectRecord } from './types/ProjectRecord'
import type { TaskRecord } from './types/TaskRecord'

export type PaletteItem =
  /** `offline`: it waits for the connection; choosing it says so. */
  | { kind: 'command'; action: Action; text: string; offline: boolean }
  | { kind: 'project'; project: ProjectRecord }
  | { kind: 'task'; task: TaskRecord; ref: string }
  | { kind: 'module'; module: ModuleRecord; project: ProjectRecord }

/** Each kind's group, in the order they come. */
export const GROUPS = {
  command: 'Commands',
  project: 'Projects',
  task: 'Work items',
  module: 'Modules',
} as const satisfies Record<PaletteItem['kind'], string>

/** Work items listed at most, as the Mac app did. */
const TASKS = 7

export function paletteItems(c: ActionContext, query: string): PaletteItem[] {
  const q = fold(query.trim())
  // In the table's order, which is its menus': Sign Out comes last, never what a stray Enter picks.
  const commands: PaletteItem[] = []
  for (const a of ACTIONS) {
    const state = a.palette ? readiness(a, c) : 'unavailable'
    if (state === 'unavailable') continue
    const text = a.paletteLabel?.(c) ?? a.name
    if (q !== '' && !fold(text).includes(q) && !fold(a.name).includes(q)) continue
    commands.push({ kind: 'command', action: a, text, offline: state === 'offline' })
  }
  if (q === '') return commands
  const found = search(c.snap, query, TASKS)
  return [
    ...commands,
    ...found.projects.map((project): PaletteItem => ({ kind: 'project', project })),
    ...found.tasks.map((task): PaletteItem => ({ kind: 'task', task, ref: taskRef(c.snap, task) })),
    ...found.modules.flatMap((module): PaletteItem[] => {
      const project = c.snap.projects[module.project_id]
      return project === undefined ? [] : [{ kind: 'module', module, project }]
    }),
  ]
}
