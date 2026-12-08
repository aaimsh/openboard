import { describe, expect, it } from 'vitest'
import spec from '../../../tests/spec/search.json'
import { fold } from './fold'
import { moduleMatches, projectMatches, queryWords, scoreTask, type TaskText } from './score'

function task(id: string, title: string, notes: string, more: Partial<TaskText> = {}): TaskText {
  return { id, title, notes, labels: [], module: null, projectName: 'website', projectKey: 'web', done: false, ...more }
}

describe('Cmd-K scoring', () => {
  it('matches every word and needs one hit on the work item', () => {
    const words = queryWords('header bug')
    expect(scoreTask(words, task('web-1', 'fix the header', '', { labels: ['bug'] }))).not.toBeNull()
    expect(scoreTask(words, task('web-2', 'fix the header', '')), 'bug is nowhere').toBeNull()
    // A project word alone lists the project, not its work items.
    expect(scoreTask(queryWords('website'), task('web-3', 'anything', ''))).toBeNull()
    expect(scoreTask(queryWords('website anything'), task('web-3', 'anything', ''))).not.toBeNull()
    expect(projectMatches(queryWords('web'), 'website', 'web', '')).toBe(true)
    expect(moduleMatches(queryWords('launch web'), 'launch', 'website', 'web')).toBe(true)
    expect(moduleMatches(queryWords('web'), 'launch', 'website', 'web')).toBe(false)
    expect(scoreTask([], task('web-1', 'x', ''))).toBeNull()
  })

  it('ranks ids, then titles, then labels, modules and notes', () => {
    const w = queryWords
    const id = scoreTask(w('WEB-12'), task('web-12', 'x', ''))!
    const idPrefix = scoreTask(w('web-1'), task('web-12', 'x', ''))!
    const starts = scoreTask(w('plan'), task('web-1', 'planning', ''))!
    const word = scoreTask(w('plan'), task('web-1', 'trip planning', ''))!
    const inside = scoreTask(w('lan'), task('web-1', 'planning', ''))!
    const label = scoreTask(w('plan'), task('web-1', 'x', '', { labels: ['planning'] }))!
    const module = scoreTask(w('plan'), task('web-1', 'x', '', { module: 'plans' }))!
    const notes = scoreTask(w('plan'), task('web-1', 'x', 'the plan'))!
    const ranks = [id, idPrefix, starts, word, inside, label, module, notes]
    for (let i = 1; i < ranks.length; i++) expect(ranks[i - 1]! > ranks[i]!, String(ranks)).toBe(true)
    const done = scoreTask(w('plan'), task('web-1', 'plan', '', { done: true }))!
    expect(done < starts, 'open work first').toBe(true)
    // Arabic, folded on both sides.
    expect(scoreTask(w('الدُّخول'), task('web-1', fold('تسجيل الدخول'), ''))).not.toBeNull()
  })

  it('scores as the server does', () => {
    for (const [query, words] of spec.words as [string, string[]][]) expect(queryWords(query), query).toEqual(words)
    for (const c of spec.scores) {
      const text = task(c.task.id, c.task.title, c.task.notes, {
        labels: c.task.labels,
        module: c.task.module,
        done: c.task.done,
      })
      expect(scoreTask(queryWords(c.query), text), `${c.query} on ${c.task.title}`).toBe(c.score)
    }
    for (const [query, yes] of spec.projects as [string, boolean][]) {
      expect(projectMatches(queryWords(query), 'website', 'web', 'our site notes'), query).toBe(yes)
    }
    for (const [query, yes] of spec.modules as [string, boolean][]) {
      expect(moduleMatches(queryWords(query), 'launch\nthe first release', 'website', 'web'), query).toBe(yes)
    }
  })
})
