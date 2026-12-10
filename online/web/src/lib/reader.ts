// What a person can see, for Markdown: where a work item's id leads, and what mentions show. The
// renderer itself is loaded when first used (`notes.svelte.ts`); this is small and loads with the
// page.
import type { Reader } from './markdown'
import { taskByRef } from './state/chat'
import { visibleDoc } from './state/docs'
import { refFor, status } from './state/query'
import type { Snapshot } from './types/Snapshot'
import { workspacePath } from './route'
import { findTask, itemHref, pathOf } from './view'

/** What this person can see: a work item's id leads to it when they can see it, and mentions show
 * people by their names now, and the work items and pages they can see, which lead to them. */
export function readerOf(snap: Snapshot, origin = location.origin): Reader {
  return {
    origin,
    taskLink: (ref) => (findTask(snap, ref) === undefined ? null : itemHref(ref)),
    person: (id) => {
      const person = Object.hasOwn(snap.people, id) ? snap.people[id] : undefined
      return person === undefined ? null : { name: person.name, me: id === snap.me }
    },
    task: (key, number) => {
      // Work items have numbers from 1; one on its way to the server has none yet.
      const task = number > 0 ? taskByRef(snap, key, number) : undefined
      if (task === undefined) return null
      const ref = refFor(key, number)
      const done = status(snap, task) === 'done'
      return { ref, title: task.title, kind: task.kind, done, href: itemHref(ref) }
    },
    page: (id) => {
      const doc = visibleDoc(snap, id)
      const href = workspacePath(snap.workspace.slug, ...pathOf({ kind: 'doc', id }))
      return doc === undefined ? null : { title: doc.title, href }
    },
  }
}
