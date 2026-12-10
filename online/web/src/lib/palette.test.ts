import { describe, expect, it } from 'vitest'
import type { ActionContext } from './actions'
import { GROUPS, paletteItems, type PaletteItem } from './palette'
import { GUEST, module, OWNER, task, TODO, uid, WEB, world } from './state/fixtures'
import type { View } from './view'

const BOARD: View = { kind: 'project', key: 'WEB', tab: 'board' }

function at(me: number, more: Partial<ActionContext> = {}): ActionContext {
  return { snap: world(me), slug: 'acme', view: BOARD, task: undefined, live: true, ...more }
}

/** What each row shows: a command's words, a project's name, a work item's id and title, a
 * module's name and its project's key. */
function shown(items: PaletteItem[]): string[] {
  return items.map((i) => {
    switch (i.kind) {
      case 'command':
        return `${GROUPS[i.kind]}: ${i.text}${i.offline ? ' (offline)' : ''}`
      case 'project':
        return `${GROUPS[i.kind]}: ${i.project.name}`
      case 'task':
        return `${GROUPS[i.kind]}: ${i.ref} ${i.task.title}`
      case 'module':
        return `${GROUPS[i.kind]}: ${i.module.name} (${i.project.key})`
    }
  })
}

describe('Cmd-K', () => {
  it('lists the commands that make sense where the page is when nothing is typed, the account last', () => {
    expect(shown(paletteItems(at(OWNER), ''))).toEqual([
      'Commands: New Work Item in Website…',
      'Commands: New Project…',
      'Commands: New Channel…',
      'Commands: New Direct Message…',
      'Commands: Invite People…',
      'Commands: Go to Home',
      'Commands: Show Work Assigned to Me',
      'Commands: Show Pinned',
      'Commands: Members',
      'Commands: Invites',
      'Commands: Audit Log',
      'Commands: Board',
      'Commands: Archive',
      'Commands: Labels and Modules',
      'Commands: Members & Access',
      'Commands: Account…',
      'Commands: Sign Out',
    ])
    const c = at(OWNER)
    expect(shown(paletteItems({ ...c, task: c.snap.tasks[uid(11)] }, '  ')), 'over a work item').toEqual([
      'Commands: New Work Item in Website…',
      'Commands: New Project…',
      'Commands: New Channel…',
      'Commands: New Direct Message…',
      'Commands: Invite People…',
      'Commands: Go to Home',
      'Commands: Show Work Assigned to Me',
      'Commands: Show Pinned',
      'Commands: Members',
      'Commands: Invites',
      'Commands: Audit Log',
      'Commands: Board',
      'Commands: Archive',
      'Commands: Labels and Modules',
      'Commands: Members & Access',
      'Commands: Pin WEB-1',
      'Commands: Archive WEB-1',
      'Commands: Account…',
      'Commands: Sign Out',
    ])
    // A guest: none of the owner's and admins' commands, and no project's away from one.
    expect(shown(paletteItems(at(GUEST, { view: { kind: 'home' } }), ''))).toEqual([
      'Commands: New Direct Message…',
      'Commands: Go to Home',
      'Commands: Show Work Assigned to Me',
      'Commands: Show Pinned',
      'Commands: Account…',
      'Commands: Sign Out',
    ])
  })

  it('shows what waits for the connection while offline, so choosing it can say so', () => {
    expect(shown(paletteItems(at(OWNER, { live: false }), 'new'))).toEqual([
      'Commands: New Work Item in Website… (offline)',
      'Commands: New Project… (offline)',
      'Commands: New Channel… (offline)',
      'Commands: New Direct Message…',
    ])
  })

  it('keeps the commands whose words hold what is typed, in any case, then what the person can see', () => {
    expect(shown(paletteItems(at(OWNER), 'SHOW'))).toEqual([
      'Commands: Show Work Assigned to Me',
      'Commands: Show Pinned',
    ])
    expect(shown(paletteItems(at(OWNER), ' web '))).toEqual([
      'Commands: New Work Item in Website…',
      'Projects: Website',
    ])
    expect(shown(paletteItems(at(OWNER), 'header'))).toEqual(['Work items: WEB-1 Header'])
    expect(shown(paletteItems(at(OWNER), 'secret'))).toEqual(['Projects: Secret', 'Work items: SEC-1 Secret plan'])
    expect(shown(paletteItems(at(GUEST), 'secret')), "nothing from a project the guest can't see").toEqual([])
    expect(shown(paletteItems(at(OWNER), 'zzz'))).toEqual([])
  })

  it('finds a command by its name too, where it says something else', () => {
    const c = at(OWNER)
    const over = { ...c, task: c.snap.tasks[uid(11)] }
    expect(shown(paletteItems(over, 'unpin'))).toEqual(['Commands: Pin WEB-1'])
    expect(shown(paletteItems(over, 'restore'))).toEqual(['Commands: Archive WEB-1'])
  })

  it('lists seven work items at most, as the Mac app did', () => {
    const c = at(OWNER)
    for (let n = 0; n < 9; n++) c.snap.tasks[uid(700 + n)] = task(700 + n, TODO, 20 + n, `Batch ${n}`, `b${n}`)
    expect(shown(paletteItems(c, 'batch'))).toHaveLength(7)
  })

  it('finds Arabic without its tashkeel and alef forms, and ids written in Arabic-Indic digits', () => {
    expect(shown(paletteItems(at(OWNER), 'تَصْمِيم الصفحه'))).toEqual(['Work items: WEB-3 تصميم الصفحة الرئيسية'])
    expect(shown(paletteItems(at(OWNER), 'web-٣'))).toEqual(['Work items: WEB-3 تصميم الصفحة الرئيسية'])
  })

  it('groups commands, projects, work items, then modules', () => {
    const c = at(OWNER)
    c.snap.modules = { [uid(600)]: module(600, WEB, 'Launch plan', 'a') }
    c.snap.tasks[uid(12)] = { ...c.snap.tasks[uid(12)]!, title: 'Plan the launch' }
    c.snap.projects[uid(WEB)] = { ...c.snap.projects[uid(WEB)]!, notes: 'Our launch' }
    expect(shown(paletteItems(c, 'launch'))).toEqual([
      'Projects: Website',
      'Work items: WEB-2 Plan the launch',
      'Modules: Launch plan (WEB)',
    ])
    expect(Object.values(GROUPS)).toEqual(['Commands', 'Projects', 'Work items', 'Modules'])
  })
})
