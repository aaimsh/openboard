// The Labels and modules tab's rules (M2's project structure tab): a project's labels and their
// colors, its modules and their open work items, what deleting one costs, and pinning a module
// (from the Overview too).
import { standInPinId, type Op } from './state/ops'
import { isOpen, labels, pinOf } from './state/query'
import { requiredText } from './state/rules'
import type { LabelRecord } from './types/LabelRecord'
import type { ModuleRecord } from './types/ModuleRecord'
import type { Snapshot } from './types/Snapshot'

/** The colors labels take, in turn (M2's). */
export const LABEL_COLORS = ['indigo', 'blue', 'teal', 'green', 'yellow', 'orange', 'red', 'pink', 'purple'] as const

/** The color after `color`: clicking a label's dot goes round them. Any other color goes to the
 * first. */
export function nextLabelColor(color: string): string {
  const i = (LABEL_COLORS as readonly string[]).indexOf(color)
  return LABEL_COLORS[(i + 1) % LABEL_COLORS.length]!
}

/** A new label named as typed, trimmed, in the next color in turn; nothing without a name. */
export function newLabel(snap: Snapshot, project: string, name: string, id: string): Op | null {
  const trimmed = requiredText(name)
  if (trimmed === null) return null
  const color = LABEL_COLORS[labels(snap, project).length % LABEL_COLORS.length]!
  return { type: 'CreateLabel', id, project_id: project, name: trimmed, color }
}

/** A new module named as typed, trimmed; nothing without a name. */
export function newModule(project: string, name: string, id: string): Op | null {
  const trimmed = requiredText(name)
  return trimmed === null ? null : { type: 'CreateModule', id, project_id: project, name: trimmed, description: '' }
}

/** Renaming a label keeps its color; nothing for an empty name or the same one. */
export function renameLabel(label: LabelRecord, name: string): Op | null {
  const trimmed = requiredText(name)
  if (trimmed === null || trimmed === label.name) return null
  return { type: 'UpdateLabel', id: label.id, name: trimmed, color: label.color }
}

/** Renaming a module keeps its description; nothing for an empty name or the same one. */
export function renameModule(module: ModuleRecord, name: string): Op | null {
  const trimmed = requiredText(name)
  if (trimmed === null || trimmed === module.name) return null
  return { type: 'UpdateModule', id: module.id, name: trimmed, description: module.description }
}

/** The module's open work items, as the tab counts them. */
export function openIn(snap: Snapshot, module: string): number {
  return Object.values(snap.tasks).filter((t) => t.module_id === module && isOpen(snap, t)).length
}

/** The work items that have the label, archived ones too: deleting it takes it off them all. */
export function labelUses(snap: Snapshot, label: string): number {
  return Object.values(snap.tasks).filter((t) => t.label_ids.includes(label)).length
}

/** The work items in the module, archived ones too. */
export function moduleUses(snap: Snapshot, module: string): number {
  return Object.values(snap.tasks).filter((t) => t.module_id === module).length
}

/** What deleting a label or module asks first when work items would lose it (the server takes a
 * label off without a trace in their history): `uses` of them. Nothing uses it: it goes at once.
 * Null when it is gone. */
export function deleteQuestion(
  snap: Snapshot,
  kind: 'label' | 'module',
  id: string,
): { name: string; uses: number; text: string } | null {
  const end = ", and this can't be undone."
  if (kind === 'label') {
    const label = snap.labels[id]
    if (label === undefined) return null
    const uses = labelUses(snap, id)
    const text =
      uses === 0
        ? "No work item has this label. Deleting it can't be undone."
        : uses === 1
          ? `1 work item has this label. Deleting it takes it off that item${end}`
          : `${uses} work items have this label. Deleting it takes it off them${end}`
    return { name: label.name, uses, text }
  }
  const module = snap.modules[id]
  if (module === undefined) return null
  const uses = moduleUses(snap, id)
  const text =
    uses === 0
      ? "No work item is in this module. Deleting it can't be undone."
      : uses === 1
        ? `1 work item is in this module. Deleting it leaves that item without a module (its history keeps the module's name)${end}`
        : `${uses} work items are in this module. Deleting it leaves them without a module (their history keeps its name)${end}`
  return { name: module.name, uses, text }
}

/** A module's Pin or Unpin (Labels and modules, the Overview): pins are each person's own, so anyone
 * who sees the project pins its modules. Not `ready` while the server hasn't made the pin: it has
 * no id there to take away yet. */
export function modulePin(snap: Snapshot, module: ModuleRecord): { pinned: boolean; ready: boolean; op: Op } {
  const pin = pinOf(snap, module.id)
  if (pin === undefined) {
    return {
      pinned: false,
      ready: true,
      op: { type: 'Pin', project_id: module.project_id, kind: 'module', item_id: module.id },
    }
  }
  return { pinned: true, ready: pin.id !== standInPinId(module.id), op: { type: 'Unpin', pin_id: pin.id } }
}
