// New project (M2's new project sheet): a name, a key, open or private. The server makes its lanes
// (Backlog, To Do, In Progress, Done) in the same step.
//
// The project shows at once, at its key's address, so the key is always sent: the one typed, or
// the one an empty field gives, which the server suggests (it knows the keys of projects this
// person can't see). The server refuses a key another project uses.
import { PROJECT_COLORS } from './state/model'
import type { Op } from './state/ops'
import { KEY_RULE, normalizedKey, requiredText, suggestedKey, uniqueKey } from './state/rules'
import { trim } from './state/text'
import type { Snapshot } from './types/Snapshot'
import type { Visibility } from './types/Visibility'

export interface ProjectForm {
  name: string
  key: string
  visibility: Visibility
}

/** The server's key for a name (`/projects/suggest-key`). */
export interface Suggestion {
  name: string
  key: string
}

/** The key a project named `name` gets when the key field is left empty: the server's suggestion
 * when it has come for this name and no project here took it since, else one made from the name
 * that no project here uses. */
export function emptyKey(snap: Snapshot, name: string, suggestion: Suggestion | null): string {
  const wanted = trim(name)
  const taken = new Set(Object.values(snap.projects).map((p) => p.key))
  if (suggestion !== null && suggestion.name === wanted && !taken.has(suggestion.key)) return suggestion.key
  return uniqueKey(suggestedKey(wanted), (key) => taken.has(key))
}

/** What the key field's note says. */
export function keyNote(name: string, key: string): string {
  return trim(name) === '' ? 'Leave empty to use a key made from the name.' : `Leave empty to use ${key}.`
}

/** The change that makes the project, with the id `id` and the key typed or else `empty`; or what
 * is wrong with the form. Projects take the colors in turn. */
export function createProject(
  snap: Snapshot,
  form: ProjectForm,
  id: string,
  empty: string,
): { op: Op } | { error: string } {
  const name = requiredText(form.name)
  if (name === null) return { error: 'A project needs a name.' }
  let key = empty
  if (trim(form.key) !== '') {
    const typed = normalizedKey(form.key)
    if (typed === null) return { error: KEY_RULE }
    key = typed
  }
  if (Object.values(snap.projects).some((p) => p.key === key)) {
    return { error: `Another project already uses the key ${key}.` }
  }
  const color = PROJECT_COLORS[Object.keys(snap.projects).length % PROJECT_COLORS.length]!
  return { op: { type: 'CreateProject', project: { id, name, key, visibility: form.visibility, color } } }
}
