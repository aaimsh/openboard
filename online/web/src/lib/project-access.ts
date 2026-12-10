// A project's Members & access tab (M3's access.rs): open or private, everyone the person can see
// with what they can do in the project and why, and the row that adds someone with a role. People
// who manage the project change it; everyone else reads it. A guest is added here to see a
// project, as editor or viewer, never manager.
import type { Op } from './state/ops'
import { addable } from './state/query'
import { isolated } from './state/text'
import type { PersonRecord } from './types/PersonRecord'
import type { ProjectRole } from './types/ProjectRole'
import type { Snapshot } from './types/Snapshot'
import type { Visibility } from './types/Visibility'

/** The Visibility box's choices, in the prototype's words. */
export const VISIBILITY: readonly { visibility: Visibility; text: string }[] = [
  { visibility: 'open', text: 'Open: every member can see and edit' },
  { visibility: 'private', text: 'Private: only the people below' },
]

export const VISIBILITY_NOTE =
  "Guests never see a project unless they're added here, open or not. Owner and admins always manage every project."

/** A row's Project role menu, in the prototype's order. */
export const ROW_ROLES: readonly ProjectRole[] = ['manager', 'editor', 'viewer']

/** The add row's role menu: editor first, as it starts. */
export const ADD_ROLES: readonly ProjectRole[] = ['editor', 'viewer', 'manager']

export const ADD_NOTE =
  'Adding a guest here is how you restrict someone to this project. A guest can be editor or viewer, never manager.'

/** In place of the add row, for everyone who doesn't manage the project. */
export const READ_ONLY_NOTE = 'Only people who manage this project can change access.'

export const GUEST_NOT_MANAGER = 'A guest can’t be a project manager. Added as editor.'

/** What the add row holds. */
export interface AddChoice {
  /** Null until someone is picked: the first person who can be added shows. */
  person: string | null
  role: ProjectRole
}

export function newAddChoice(): AddChoice {
  return { person: null, role: 'editor' }
}

/** The person to add: the one picked if they can still be added, else the first who can. */
export function personIn(choice: AddChoice, snap: Snapshot, project: string): PersonRecord | undefined {
  const people = addable(snap, project)
  return people.find((p) => p.id === choice.person) ?? people[0]
}

type SetProjectMember = Extract<Op, { type: 'SetProjectMember' }>

/** The change "Add to project" makes, and the note that goes with it: a guest picked as manager is
 * added as editor. Null when nobody can be added. */
export function addOp(
  choice: AddChoice,
  snap: Snapshot,
  project: string,
): { op: SetProjectMember; note: string | null } | null {
  const person = personIn(choice, snap, project)
  if (person === undefined) return null
  const demoted = person.role === 'guest' && choice.role === 'manager'
  return {
    op: { type: 'SetProjectMember', project_id: project, user: person.id, role: demoted ? 'editor' : choice.role },
    note: demoted ? GUEST_NOT_MANAGER : null,
  }
}

/** A person in the add row's menu: "Omar Member (member)". The name is isolated, so one in Arabic
 * doesn't pull the role to its side (M3 found that). */
export function offered(person: PersonRecord): string {
  return `${isolated(person.name)} (${person.role})`
}
