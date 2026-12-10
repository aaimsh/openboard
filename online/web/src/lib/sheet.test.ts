import { describe, expect, it } from 'vitest'
import { personMention, readable } from './state/chat-rules'
import { label, OWNER, uid, VIEWER, WEB, world } from './state/fixtures'
import {
  ago,
  assigneeOptions,
  changeTitle,
  changeValue,
  dueEdit,
  laneMove,
  notesEdit,
  showsValues,
  storedNotes,
  titleEdit,
  toggledLabels,
} from './sheet'

describe('the work item sheet', () => {
  it('saves a title when it was edited, trimmed, and gives an emptied one back', () => {
    expect(titleEdit('Header bar', 'Header', 'Header')).toEqual({ save: 'Header bar' })
    expect(titleEdit('  Header bar ', 'Header', 'Header')).toEqual({ save: 'Header bar' })
    expect(titleEdit('Header', 'Header', 'Header'), 'not edited').toBeNull()
    expect(titleEdit('Header ', 'Header', 'Header'), 'the same title').toBeNull()
    expect(titleEdit('Head', 'Header', 'Head'), 'what someone else saved meanwhile').toBeNull()
    expect(titleEdit('  ', 'Header', 'Header')).toBe('restore')
    expect(titleEdit('', 'Header', 'Header')).toBe('restore')
  })

  it('saves notes as typed when they were edited', () => {
    expect(notesEdit('New text ', 'Old', 'Old')).toBe('New text ')
    expect(notesEdit('Old', 'Old', 'Old')).toBeNull()
    expect(notesEdit('Theirs', 'Old', 'Theirs'), 'the same as saved').toBeNull()
    expect(notesEdit('', 'Old', 'Old'), 'emptied notes are saved empty').toBe('')
  })

  it('shows people in the notes by name, and stores them as mentions', () => {
    const maya = personMention(uid(OWNER), 'Maya Owner')
    // The second name was typed by hand: as long as the box is as it showed, it stays text.
    const notes = `Ask ${maya} or @Maya Owner\n\nSee @WEB-2`
    const [box, named] = readable(notes)
    expect(box).toBe('Ask @Maya Owner or @Maya Owner\n\nSee @WEB-2')
    expect(storedNotes(box, box, named, notes)).toBe(notes)
    expect(storedNotes(`${box}!`, box, named, notes), 'once edited, each name shown stands for its mention').toBe(
      `Ask ${maya} or ${maya}\n\nSee @WEB-2!`,
    )
    expect(storedNotes('Ask @Maya Owner', box, named, notes)).toBe(`Ask ${maya}`)
    expect(storedNotes('', box, named, notes)).toBe('')
  })

  it('saves a due date when it was changed, clears an emptied one, and refuses a partial one', () => {
    expect(dueEdit('2026-12-24', true, '', null)).toEqual({ save: '2026-12-24' })
    expect(dueEdit('', true, '2026-12-24', '2026-12-24')).toEqual({ save: null })
    expect(dueEdit('2026-12-24', true, '2026-12-24', '2026-12-24')).toBeNull()
    expect(dueEdit('', true, '', null)).toBeNull()
    expect(dueEdit('2026-12-31', true, '2026-12-24', '2026-12-31'), 'already saved by someone else').toBeNull()
    expect(dueEdit('', false, '2026-12-24', '2026-12-24')).toEqual({ error: 'Finish the due date, or clear it.' })
    expect(dueEdit('2026-02-30', true, '', null)).toEqual({ error: 'Due dates are YYYY-MM-DD.' })
  })

  it('keeps labels in the project’s order as they are ticked and unticked', () => {
    const snap = world(OWNER)
    const labels = [label(301, WEB, 'Bug', 'a'), label(302, WEB, 'Design', 'b'), label(303, WEB, 'Copy', 'c')]
    snap.labels = Object.fromEntries(labels.map((l) => [l.id, l]))
    const t = { ...snap.tasks[uid(11)]!, label_ids: [uid(303)] }
    expect(toggledLabels(snap, t, uid(301))).toEqual([uid(301), uid(303)])
    expect(toggledLabels(snap, { ...t, label_ids: [uid(301), uid(303)] }, uid(301))).toEqual([uid(303)])
    expect(toggledLabels(snap, { ...t, label_ids: [uid(303), uid(301)] }, uid(302))).toEqual([
      uid(301),
      uid(302),
      uid(303),
    ])
  })

  it('moves an item to the top of the lane chosen as its status', () => {
    const t = world(OWNER).tasks[uid(11)]!
    expect(laneMove(t, uid(13))).toEqual({ type: 'MoveTask', id: t.id, lane_id: uid(13), after: null, before: null })
    expect(laneMove(t, t.lane_id), 'its own lane').toBeNull()
  })

  it('offers no one and the people who can edit, and keeps the assignee while they can’t any more', () => {
    const snap = world(OWNER)
    const t = snap.tasks[uid(11)]!
    expect(assigneeOptions(snap, t).map((c) => c.text)).toEqual(['None', 'Gus Guest', 'Maya Owner', 'Omar Member'])
    const viewed = { ...t, assignee_id: uid(VIEWER) }
    expect(assigneeOptions(snap, viewed).map((c) => c.text)).toEqual([
      'None',
      'Gus Guest',
      'Maya Owner',
      'Omar Member',
      'Vera Viewer',
    ])
    expect(assigneeOptions(snap, t)[0]).toEqual({ value: '', text: 'None' })
  })

  it('reads its history as people do', () => {
    expect(changeTitle('created')).toBe('Created')
    expect(changeTitle('due date')).toBe('Due date')
    expect(changeTitle('labels')).toBe('Labels')
    expect(changeValue('')).toBe('None')
    expect(changeValue('High')).toBe('High')
    expect(['created', 'archived', 'restored', 'title', 'status'].map(showsValues)).toEqual([
      false,
      false,
      false,
      true,
      true,
    ])
  })

  it('says when, as the prototype does, with the year when it isn’t this one', () => {
    const now = new Date('2026-12-08T12:00:00Z')
    expect(ago('2026-12-08T11:59:45Z', now)).toBe('just now')
    expect(ago('2026-12-08T12:00:30Z', now), 'a clock a little ahead').toBe('just now')
    expect(ago('2026-12-08T11:55:00Z', now)).toBe('5m ago')
    expect(ago('2026-12-08T11:01:00Z', now)).toBe('59m ago')
    expect(ago('2026-12-08T10:30:00Z', now)).toBe('2h ago')
    expect(ago('2026-12-07T12:30:00Z', now)).toBe('24h ago')
    expect(ago('2026-12-05T12:00:00Z', now)).toBe('Dec 5')
    expect(ago('2025-12-05T12:00:00Z', now)).toBe('Dec 5, 2025')
  })
})
