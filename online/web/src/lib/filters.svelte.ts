// Each project's board filters, kept while the page is open (the desktop app kept them per window),
// and forgotten when the person signs out.
import type { Filter } from './state/query'

const NONE: Filter = {}

class Filters {
  #byProject = $state.raw<Readonly<Record<string, Filter>>>({})

  of(project: string): Filter {
    return this.#byProject[project] ?? NONE
  }

  set(project: string, filter: Filter): void {
    this.#byProject = { ...this.#byProject, [project]: filter }
  }

  clear(): void {
    this.#byProject = {}
  }
}

export const filters = new Filters()
