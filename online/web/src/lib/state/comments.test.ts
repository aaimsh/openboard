import { describe, expect, it } from 'vitest'
import type { CommentRecord } from '../types/CommentRecord'
import type { EventEnvelope } from '../types/EventEnvelope'
import { Comments, commentRecord } from './comments'
import { uid } from './fixtures'

const task = uid(1)
const other = uid(2)
const comment = (n: number, over: Partial<CommentRecord> = {}): CommentRecord => ({
  id: uid(100 + n),
  task_id: task,
  project_id: uid(9),
  author_id: uid(5),
  body: `comment ${n}`,
  mentions: [],
  created_at: `2026-12-13T10:00:0${n}Z`,
  edited_at: null,
  deleted_at: null,
  ...over,
})
const event = (kind: string, data: unknown, seq = 1): EventEnvelope =>
  ({ seq, at: '2026-12-13T10:00:00Z', actor_id: null, scope: 'project', kind, data }) as unknown as EventEnvelope

describe('comments', () => {
  it('read from events as serde reads them', () => {
    expect(commentRecord(comment(1))).toEqual(comment(1))
    expect(commentRecord({ ...comment(1), edited_at: undefined })).toEqual(comment(1))
    expect(commentRecord({ ...comment(1), task_id: 'x' })).toBeNull()
    expect(commentRecord({ ...comment(1), mentions: ['nope'] })).toBeNull()
    expect(commentRecord({ ...comment(1), created_at: 'never' })).toBeNull()
    expect(commentRecord(null)).toBeNull()
  })

  it('follow only open work items, oldest first, whichever came first', () => {
    const c = new Comments()
    expect(c.onEvent(event('comment.created', comment(1)))).toBe(false)
    const thread = c.follow(task)
    expect(c.onEvent(event('comment.created', comment(3)))).toBe(true)
    expect(c.onEvent(event('comment.created', { ...comment(4), task_id: other }))).toBe(false)
    expect(c.onEvent(event('task.updated', comment(5)))).toBe(false)
    // The answer, read before the event's comment was posted, doesn't take it away.
    c.loaded(task, [comment(2), comment(1)])
    expect(thread.loaded).toBe(true)
    expect(thread.list().map((x) => x.body)).toEqual(['comment 1', 'comment 2', 'comment 3'])
  })

  it('keep an edit or a deletion over an older copy', () => {
    const c = new Comments()
    const thread = c.follow(task)
    const edited = comment(1, { body: 'new', edited_at: '2026-12-13T11:00:00Z' })
    c.onEvent(event('comment.updated', edited))
    c.loaded(task, [comment(1)])
    expect(thread.list()[0]!.body).toBe('new')
    const gone = comment(1, { body: '', deleted_at: '2026-12-13T11:30:00Z', edited_at: '2026-12-13T11:00:00Z' })
    c.onEvent(event('comment.deleted', gone))
    c.answered(edited)
    expect(thread.list()[0]!.deleted_at).not.toBeNull()
  })

  it('show what this person posts at once, until the server has it or refuses it', () => {
    const c = new Comments()
    const thread = c.follow(task)
    c.loaded(task, [comment(1)])
    c.sending(comment(2, { created_at: '2026-12-13T09:00:00Z' }))
    // On its way, it shows last, whatever its time.
    expect(thread.list().map((x) => x.body)).toEqual(['comment 1', 'comment 2'])
    c.answered(comment(2))
    expect(thread.sending.size).toBe(0)
    c.sending(comment(3))
    c.unsent(task, comment(3).id)
    expect(thread.list()).toHaveLength(2)
  })

  it('forget a work item once no sheet follows it, and read again after a reload', () => {
    const c = new Comments()
    c.follow(task)
    c.follow(task)
    c.loaded(task, [comment(1)])
    c.reloaded()
    expect(c.threads.get(task)!.loaded).toBe(false)
    expect(c.reloads).toBe(1)
    c.unfollow(task)
    expect(c.threads.has(task)).toBe(true)
    c.unfollow(task)
    expect(c.threads.has(task)).toBe(false)
    expect(c.loaded(task, [comment(1)])).toBe(false)
  })
})
