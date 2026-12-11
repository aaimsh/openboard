// A project's Overview tab's rules (the Mac app's, M6): what its bars fill and what their parts are
// called. Its numbers are the client state's (`state/query.ts`, overview()).
import type { Overview } from './state/query'
import type { TaskStatus } from './types/TaskStatus'

/** The Overview's own icons, drawn as the app's are (`icons.ts`): open, in progress, overdue and
 * done as circles, the progress card's chart, and the Labels card's tag. */
export const OVERVIEW_ICONS = {
  open: 'M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0',
  doing: 'M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0M12 3v18M12 7h4M12 12h5M12 17h4',
  overdue: 'M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0M12 7.5v5.5M12 16.5h.01',
  done: 'M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0M8 12.5l2.7 2.7L16 9.5',
  chart: 'M4 20h16M7 16v-4M12 16V6M17 16v-7',
  tag: 'M3 4.5v6.3a1 1 0 0 0 .3.7l9.2 9.2a1 1 0 0 0 1.4 0l6.3-6.3a1 1 0 0 0 0-1.4L11.2 3.8a1 1 0 0 0-.7-.3H4a1 1 0 0 0-1 1zM7.5 8h.01',
}

/** The progress bar's legend, for each status (the Mac app's words). */
export const PROGRESS_TITLES: Readonly<Record<TaskStatus, string>> = {
  done: 'Done',
  doing: 'In progress',
  todo: 'To do',
  backlog: 'Backlog',
}

/** How much of a bar `n` of `all` fills, from 0 to 1; nothing of nothing fills none of it. */
export function share(n: number, all: number): number {
  return all <= 0 ? 0 : Math.min(1, n / all)
}

/** The progress bar's parts: done, in progress, to do and backlog, each its share of the project's
 * work items, leaving out a status with none. */
export function progressParts(o: Overview): { status: TaskStatus; share: number }[] {
  return o.byStatus.filter(([, n]) => n > 0).map(([status, n]) => ({ status, share: share(n, o.total) }))
}
