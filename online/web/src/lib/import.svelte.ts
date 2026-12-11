// Import (File > Import…, and Settings' Data; the owner and admins, as M6's): an OpenBoard export
// file, merged into the workspace or replacing every project in it (asked twice), with who sees the
// projects it makes; then what came in. The workspace reloads for everyone when it is done (the
// server's `import.done`). Its answer shows in its dialog, or as a toast once the dialog is closed.
import { ApiError } from './api'
import { importText, type Call, type ImportMode } from './state/calls'
import { byteLength, isolated } from './state/text'
import type { ImportSummary } from './types/ImportSummary'
import type { JsonValue } from './types/serde_json/JsonValue'
import type { Visibility } from './types/Visibility'

/** The most the server takes in an import, in bytes (its `import_body_limit`). */
export const IMPORT_LIMIT = 20 * 1024 * 1024

/** Whether the file's JSON, as it is sent, is more than the server takes. */
export function tooLarge(file: JsonValue, limit = IMPORT_LIMIT): boolean {
  return byteLength(JSON.stringify(file)) > limit
}

// A file's name in a sentence is isolated (FSI, PDI), so an Arabic one keeps what follows it in place.
function tooLargeText(name: string): string {
  return `“${isolated(name)}” is too large to import: the server takes files of up to ${IMPORT_LIMIT / 2 ** 20} MB.`
}

/** Why a picked file wasn't imported when the browser couldn't read it. */
export function unreadable(name: string): string {
  return `“${isolated(name)}” couldn't be read.`
}

/** Why a picked file isn't even read, from its size alone (no export file's spaces and line breaks
 * make up for five times what the server takes); null when it is read. */
export function sizeRefusal(name: string, size: number): string | null {
  return size > 5 * IMPORT_LIMIT ? tooLargeText(name) : null
}

/** The picked file's text as an export file (a JSON object, which the server reads), or why it
 * can't be imported. */
export function readExport(name: string, text: string): { file: JsonValue } | { refusal: string } {
  let file: unknown
  try {
    file = JSON.parse(text)
  } catch {
    file = null
  }
  if (typeof file !== 'object' || file === null || Array.isArray(file)) {
    return { refusal: `“${isolated(name)}” isn't an OpenBoard export file.` }
  }
  if (tooLarge(file as JsonValue)) return { refusal: tooLargeText(name) }
  return { file: file as JsonValue }
}

/** Where an import is: choosing Merge or Replace All, Replace All asked again, on its way to the
 * server, or done. */
export type ImportStep = 'choose' | 'confirm-replace' | 'sending' | 'done'

/** An export file being imported, from the moment it is picked. */
export class ImportJob {
  /** The file's name, as picked. */
  readonly name: string
  /** Who sees the projects it makes. */
  visibility = $state<Visibility>('open')
  step = $state<ImportStep>('choose')
  /** Why the server refused it, until the next try. */
  error = $state<string | null>(null)
  /** What came in, in words, once done. */
  done = $state<string | null>(null)

  // Not state: a file can be large, and it is only sent.
  readonly #file: JsonValue
  readonly #call: (call: Call) => Promise<ImportSummary>
  readonly #toast: (text: string) => void
  #shown = true

  constructor(
    name: string,
    file: JsonValue,
    call: (call: Call) => Promise<ImportSummary>,
    toast: (text: string) => void,
  ) {
    this.name = name
    this.#file = file
    this.#call = call
    this.#toast = toast
  }

  /** Replace All's second question, or back to the choice. */
  ask(step: 'choose' | 'confirm-replace'): void {
    if (this.step !== 'choose' && this.step !== 'confirm-replace') return
    this.step = step
    this.error = null
  }

  /** Sends the file: Merge from the choice, Replace All once asked again. Not twice while it is on
   * its way, nor once the dialog is closed. */
  async send(mode: ImportMode): Promise<void> {
    if (!this.#shown || this.step !== (mode === 'merge' ? 'choose' : 'confirm-replace')) return
    this.step = 'sending'
    this.error = null
    let text: string
    let ok: boolean
    try {
      text = importText(await this.#call({ type: 'Import', mode, visibility: this.visibility, file: this.#file }))
      ok = true
    } catch (e) {
      text = e instanceof ApiError ? e.message : String(e)
      ok = false
    }
    if (!this.#shown) {
      this.#toast(text)
    } else if (ok) {
      this.step = 'done'
      this.done = text
    } else {
      this.step = 'choose'
      this.error = text
    }
  }

  /** The dialog closed: an answer still on its way comes as a toast. */
  close(): void {
    this.#shown = false
  }
}
