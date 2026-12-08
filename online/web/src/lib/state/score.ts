// Cmd-K search scoring (ob_shared::search::score), the Mac app's table over folded text.
//
// The query is split into words. A work item matches when every word is found somewhere on it:
// its title, notes, id (`WEB-12`), labels, module, or its project's name and key. At least one
// word has to hit the item itself, so typing a project name lists the project, not all of its
// work. Ranked: an exact id first, then titles that start with a word, then titles that contain
// it, then labels, modules and notes. Open work gets a small lift.
import { fold } from './fold'
import { words } from './text'

/** Projects and modules are capped at this many each; work items at the caller's limit. */
export const MAX_OTHER_RESULTS = 8

export function queryWords(query: string): string[] {
  return words(fold(query))
}

/** A work item's text, already folded. */
export interface TaskText {
  /** `web-12`. */
  id: string
  title: string
  notes: string
  labels: readonly string[]
  module: string | null
  projectName: string
  projectKey: string
  done: boolean
}

/** Rust's `!char::is_alphanumeric`: what splits a title into parts. */
const NOT_ALPHANUMERIC = /[^\p{Alphabetic}\p{N}]/u

function inProject(word: string, name: string, key: string): boolean {
  return name.includes(word) || key.includes(word)
}

export function scoreTask(words: readonly string[], task: TaskText): number | null {
  if (words.length === 0) return null
  let score = 0
  let hitsTask = false
  let parts: string[] | null = null
  for (const word of words) {
    let hit: number
    if (task.id === word) hit = 100
    else if (task.id.startsWith(word) && word.includes('-')) hit = 80
    else if (task.title.startsWith(word)) hit = 40
    else if ((parts ??= task.title.split(NOT_ALPHANUMERIC)).some((part) => part.startsWith(word))) hit = 30
    else if (task.title.includes(word)) hit = 20
    else if (task.labels.some((label) => label.includes(word))) hit = 12
    else if (task.module !== null && task.module.includes(word)) hit = 10
    else if (task.notes.includes(word)) hit = 6
    else if (inProject(word, task.projectName, task.projectKey)) hit = 1
    else return null
    hitsTask ||= hit > 1
    score += hit
  }
  if (!hitsTask) return null
  return task.done ? score : score + 5
}

/** Every word is in the project's name, key or notes. */
export function projectMatches(words: readonly string[], name: string, key: string, notes: string): boolean {
  return words.length > 0 && words.every((w) => inProject(w, name, key) || notes.includes(w))
}

/** Some word is in the module, and every word is in the module or its project. */
export function moduleMatches(
  words: readonly string[],
  text: string,
  projectName: string,
  projectKey: string,
): boolean {
  return (
    words.some((w) => text.includes(w)) &&
    words.every((w) => text.includes(w) || inProject(w, projectName, projectKey))
  )
}
