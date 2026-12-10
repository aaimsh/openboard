// Pages in the client (ob_client::docs): what this person may do with one. (The tree, editing and
// the rest come with the pages' screens, in W4.)
import type { DocRecord } from '../types/DocRecord'
import type { Snapshot } from '../types/Snapshot'
import { Level, docLevel } from './access'
import { me, level as projectLevel } from './query'

/** What this person may do with a page now: nothing (it's hidden), read it, or edit it. */
export function level(snap: Snapshot, doc: DocRecord): Level {
  const person = me(snap)
  if (person === undefined) return Level.None
  const projectId = doc.project_id
  const project = projectId === null ? null : projectLevel(snap, projectId)
  const projectArchived =
    projectId !== null && Object.hasOwn(snap.projects, projectId) && snap.projects[projectId]!.archived_at !== null
  return docLevel(person.role, person.deactivated, { project, projectArchived, archived: doc.archived_at !== null })
}

/** The page with this id, if this person can see it. */
export function visibleDoc(snap: Snapshot, id: string): DocRecord | undefined {
  const doc = Object.hasOwn(snap.docs, id) ? snap.docs[id] : undefined
  return doc !== undefined && level(snap, doc) > Level.None ? doc : undefined
}
