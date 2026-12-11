// Project Settings, the Mac app's sheet as M6 made it (`project_settings.rs`): the name, its key,
// what the project is for, and its icon; its theme in the theme editor. Save sends only what the
// person changed; Cancel keeps nothing. Labels and modules are on the project's Labels and modules
// tab.
import type { Overlay } from './overlay'
import { Level } from './state/access'
import type { ProjectPatch } from './state/ops'
import { level } from './state/query'
import { KEY_RULE, normalizedKey, requiredText } from './state/rules'
import { trim } from './state/text'
import type { Snapshot } from './types/Snapshot'

export interface SettingsForm {
  name: string
  key: string
  notes: string
  icon: string
}

/** The field a refusal is about, if it is about one. */
export type Fault = 'name' | 'key' | null

/** What Save sends: the fields the person changed since the sheet opened as `opened`, unless the
 * project has that already (nothing at all when none did), so a field they left alone never undoes
 * someone else's change to it (M6 sent every field that differed from the project). Refuses an
 * empty name, and a key that isn't one or that another project here has, naming the field at fault. */
export function settingsPatch(
  snap: Snapshot,
  project: string,
  form: SettingsForm,
  opened: SettingsForm,
): { patch: ProjectPatch } | { fault: Fault; why: string } {
  const p = Object.hasOwn(snap.projects, project) ? snap.projects[project] : undefined
  if (p === undefined) return { fault: null, why: 'This project is gone.' }
  const name = requiredText(form.name)
  if (name === null) return { fault: 'name', why: 'A project needs a name.' }
  const key = normalizedKey(form.key)
  if (key === null) return { fault: 'key', why: KEY_RULE }
  const changed = (field: keyof SettingsForm, value: string) => value !== opened[field] && value !== p[field]
  if (changed('key', key) && Object.values(snap.projects).some((o) => o.id !== p.id && o.key === key)) {
    return { fault: 'key', why: `Another project already uses the key ${key}.` }
  }
  const patch: ProjectPatch = {}
  if (changed('name', name)) patch.name = name
  if (changed('key', key)) patch.key = key
  if (changed('notes', form.notes)) patch.notes = form.notes
  if (changed('icon', form.icon)) patch.icon = form.icon
  return { patch }
}

/** What the note under the name says: how work items show with the key typed (the project's own
 * while the field is empty). */
export function keyExample(project: { key: string }, typed: string): string {
  const key = trim(typed).toUpperCase()
  return `Work items show as ${key === '' ? project.key : key}-12`
}

/** Whether this person can change the project's name, key, icon and theme: its managers can, an
 * archived project's too (to restore it, the access rule keeps their level). */
export function canChangeLook(snap: Snapshot, project: string): boolean {
  return level(snap, project) >= Level.Manage
}

/** The refusal the Project menu gives others. */
export const MANAGERS_ONLY = "Only the project's managers can change its settings."

/** Whether a project's dialog (Project Settings, Change Icon, the theme editor) stays open: not once
 * the project is gone, or the person no longer manages it. Other dialogs aren't a project's. */
export function projectDialogStays(snap: Snapshot, overlay: Overlay): boolean {
  if (overlay.kind !== 'project-settings' && overlay.kind !== 'change-icon' && overlay.kind !== 'theme') return true
  return Object.hasOwn(snap.projects, overlay.project) && canChangeLook(snap, overlay.project)
}
