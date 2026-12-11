// Manage Projects (M6's sheet) and deleting a project: who may do what, what they say, and which of
// these dialogs stay open as the workspace changes under them (Import's too).
import type { Overlay } from './overlay'
import { Level } from './state/access'
import { canImport, level, myRole } from './state/query'
import type { Snapshot } from './types/Snapshot'

export const NO_PROJECTS = 'No projects.'
export const NO_ARCHIVED = 'Archived projects show here. They are read-only until a manager restores them.'
export const MOVE_NOTE = "Drag projects to change their order. The order is the workspace's: everyone sees it."
export const DELETE_NOTE =
  "Its lanes, labels, modules, work items, pages and channel are deleted too, for everyone. You can't undo this. Archive it instead to keep it, read-only."

/** Everyone but guests opens Manage Projects and changes the order of projects, which is the
 * workspace's (guests don't share it). */
export function canReorder(snap: Snapshot): boolean {
  const role = myRole(snap)
  return role !== undefined && role !== 'guest'
}

/** A project's managers archive, restore and delete it (they keep their level on an archived one). */
export function managesProject(snap: Snapshot, project: string): boolean {
  return level(snap, project) >= Level.Manage
}

/** Whether Manage Projects, a project's Delete question or Import stays open: not once the person
 * can't do what it is for any more, or the project is gone. Other dialogs aren't these. */
export function manageDialogStays(snap: Snapshot, overlay: Overlay): boolean {
  switch (overlay.kind) {
    case 'manage-projects':
      return canReorder(snap)
    case 'delete-project':
      // A project that is gone has no level.
      return managesProject(snap, overlay.project)
    case 'import':
      return canImport(snap)
    default:
      return true
  }
}
