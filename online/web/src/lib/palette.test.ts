import { describe, expect, it } from 'vitest'
import type { ActionContext } from './actions'
import { GROUPS, messageItems, messageQuery, paletteItems, type PaletteItem } from './palette'
import {
  chatWorld,
  DM_OWNER_MEMBER,
  doc,
  docsWorld,
  GENERAL,
  GUEST,
  LEADS,
  MEMBER,
  message,
  module,
  OWNER,
  task,
  TODO,
  uid,
  WEB,
  WEB_CHANNEL,
  world,
} from './state/fixtures'
import type { View } from './view'

const BOARD: View = { kind: 'project', key: 'WEB', tab: 'board' }

function at(me: number, more: Partial<ActionContext> = {}): ActionContext {
  return {
    snap: world(me),
    slug: 'acme',
    view: BOARD,
    task: undefined,
    live: true,
    pageHolder: null,
    reading: false,
    layout: 'kanban',
    ...more,
  }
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
      case 'channel':
        return `${GROUPS[i.kind]}: ${i.title}`
      case 'person':
        return `${GROUPS[i.kind]}: ${i.person.name}${i.offline ? ' (offline)' : ''}`
      case 'page':
        return `${GROUPS[i.kind]}: ${i.page.title}${i.page.archived_at === null ? '' : ' (archived)'}`
      case 'message':
        return `${GROUPS[i.kind]}: ${i.place} · ${i.who}: ${i.text}`
    }
  })
}

describe('Cmd-K', () => {
  it('lists the commands that make sense where the page is when nothing is typed, the account last', () => {
    expect(shown(paletteItems(at(OWNER), ''))).toEqual([
      'Commands: New Work Item in Website…',
      'Commands: New Project…',
      'Commands: New Page in Website',
      'Commands: New Channel…',
      'Commands: New Direct Message…',
      'Commands: Invite People…',
      'Commands: Import…',
      'Commands: Go to Home',
      'Commands: Show Work Assigned to Me',
      'Commands: Show Pinned',
      'Commands: Members',
      'Commands: Invites',
      'Commands: Audit Log',
      'Commands: Board',
      'Commands: Overview',
      'Commands: Docs',
      'Commands: Archive',
      'Commands: Labels and Modules',
      'Commands: Members & Access',
      'Commands: Show as List',
      'Commands: Project Settings for Website…',
      'Commands: Change Icon of Website…',
      'Commands: Edit Theme of Website…',
      'Commands: Manage Projects…',
      'Commands: Archive Website',
      'Commands: Delete Website…',
      'Commands: Settings…',
      'Commands: Account…',
      'Commands: New API Token…',
      'Commands: Sign Out',
    ])
    const c = at(OWNER)
    expect(shown(paletteItems({ ...c, task: c.snap.tasks[uid(11)] }, '  ')), 'over a work item').toEqual([
      'Commands: New Work Item in Website…',
      'Commands: New Project…',
      'Commands: New Page in Website',
      'Commands: New Channel…',
      'Commands: New Direct Message…',
      'Commands: Invite People…',
      'Commands: Import…',
      'Commands: Go to Home',
      'Commands: Show Work Assigned to Me',
      'Commands: Show Pinned',
      'Commands: Members',
      'Commands: Invites',
      'Commands: Audit Log',
      'Commands: Board',
      'Commands: Overview',
      'Commands: Docs',
      'Commands: Archive',
      'Commands: Labels and Modules',
      'Commands: Members & Access',
      'Commands: Show as List',
      'Commands: Project Settings for Website…',
      'Commands: Change Icon of Website…',
      'Commands: Edit Theme of Website…',
      'Commands: Manage Projects…',
      'Commands: Archive Website',
      'Commands: Delete Website…',
      'Commands: Pin WEB-1',
      'Commands: Archive WEB-1',
      'Commands: Settings…',
      'Commands: Account…',
      'Commands: New API Token…',
      'Commands: Sign Out',
    ])
    // A guest: none of the owner's and admins' commands, and no project's away from one.
    expect(shown(paletteItems(at(GUEST, { view: { kind: 'home' } }), ''))).toEqual([
      'Commands: New Direct Message…',
      'Commands: Go to Home',
      'Commands: Show Work Assigned to Me',
      'Commands: Show Pinned',
      'Commands: Settings…',
      'Commands: Account…',
      'Commands: New API Token…',
      'Commands: Sign Out',
    ])
  })

  it('shows what waits for the connection while offline, so choosing it can say so', () => {
    expect(shown(paletteItems(at(OWNER, { live: false }), 'new'))).toEqual([
      'Commands: New Work Item in Website… (offline)',
      'Commands: New Project… (offline)',
      'Commands: New Page in Website (offline)',
      'Commands: New Channel… (offline)',
      'Commands: New Direct Message…',
      'Commands: New API Token… (offline)',
    ])
  })

  it('keeps the commands whose words hold what is typed, in any case, then what the person can see', () => {
    expect(shown(paletteItems(at(OWNER), 'SHOW'))).toEqual([
      'Commands: Show Work Assigned to Me',
      'Commands: Show Pinned',
      'Commands: Show as List',
    ])
    expect(shown(paletteItems(at(OWNER), ' web '))).toEqual([
      'Commands: New Work Item in Website…',
      'Commands: New Page in Website',
      'Commands: Project Settings for Website…',
      'Commands: Change Icon of Website…',
      'Commands: Edit Theme of Website…',
      'Commands: Archive Website',
      'Commands: Delete Website…',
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
    expect(shown(paletteItems(over, 'restore'))).toEqual(['Commands: Archive Website', 'Commands: Archive WEB-1'])
    expect(shown(paletteItems(c, 'kanban'))).toEqual(['Commands: Show as List'])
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
    expect(Object.values(GROUPS)).toEqual([
      'Commands',
      'Projects',
      'Work items',
      'Modules',
      'Channels',
      'People',
      'Pages',
      'Messages',
    ])
  })

  it('finds channels by their names as rows show them, and people to message by name or email', () => {
    const chat = (me: number) => at(me, { snap: chatWorld(me) })
    expect(shown(paletteItems(chat(OWNER), 'gen'))).toEqual(['Channels: #general'])
    expect(shown(paletteItems(chat(OWNER), '#LEA')), 'the # too, in any case').toEqual(['Channels: #leads'])
    expect(shown(paletteItems(chat(OWNER), 'omar')), 'a direct message by the other person').toEqual([
      'Channels: Omar Member',
      'People: Omar Member',
    ])
    expect(shown(paletteItems(chat(OWNER), 'acme.test')), 'by email, by name, not oneself').toEqual([
      'People: Gus Guest',
      'People: Omar Member',
      'People: Vera Viewer',
    ])
    expect(shown(paletteItems(chat(OWNER), '#')), 'as the sidebar lists them').toEqual([
      'Channels: #general',
      'Channels: #leads',
      'Channels: #web',
    ])
    expect(shown(paletteItems(chat(OWNER), 'e')).filter((row) => row.startsWith('Channels'))).toEqual([
      'Channels: #general',
      'Channels: #leads',
      'Channels: #web',
      'Channels: Omar Member',
    ])
    // A guest finds only the channels they can see.
    expect(shown(paletteItems(chat(GUEST), 'lead'))).toEqual([])
    expect(shown(paletteItems(chat(GUEST), 'web'))).toEqual([
      'Commands: New Work Item in Website…',
      'Commands: New Page in Website',
      'Projects: Website',
      'Channels: #web',
    ])
    expect(shown(paletteItems(at(OWNER, { snap: chatWorld(OWNER), live: false }), 'acme')), 'offline').toEqual([
      'People: Gus Guest (offline)',
      'People: Omar Member',
      'People: Vera Viewer (offline)',
    ])
    const left = chatWorld(OWNER)
    left.people[uid(MEMBER)] = { ...left.people[uid(MEMBER)]!, deactivated: true }
    expect(shown(paletteItems(at(OWNER, { snap: left }), 'omar')), 'no one deactivated to message').toEqual([
      'Channels: Omar Member',
    ])
  })

  it('finds pages by their title or their text as it reads, after people, five at most', () => {
    const c = at(OWNER, { snap: docsWorld(OWNER) })
    expect(shown(paletteItems(c, 'handbook'))).toEqual(['Pages: Handbook'])
    expect(shown(paletteItems(c, 'HOW WE')), 'in its text').toEqual(['Pages: Handbook'])
    expect(shown(paletteItems(c, 'الاطلاق')), 'Arabic without its alef forms').toEqual(['Pages: Launch plan'])
    expect(shown(paletteItems(c, 'secret'))).toEqual([
      'Projects: Secret',
      'Work items: SEC-1 Secret plan',
      'Pages: Spec',
    ])
    expect(shown(paletteItems(c, '')), 'only commands while nothing is typed').not.toContain('Pages: Handbook')
    expect(shown(paletteItems(at(GUEST, { snap: docsWorld(GUEST) }), 'spec')), "none the person can't see").toEqual([])
    const left = docsWorld(OWNER)
    left.people[uid(OWNER)] = { ...left.people[uid(OWNER)]!, deactivated: true }
    expect(shown(paletteItems(at(OWNER, { snap: left }), 'handbook')), 'nor any once deactivated').toEqual([])

    // Mentions read by their names: the markup around them isn't something anyone typed.
    const named = docsWorld(OWNER)
    named.docs[uid(410)] = doc(410, null, null, 'Rota', `Ask @[Omar Member](user:${uid(MEMBER)}) first`, 'z')
    expect(shown(paletteItems(at(OWNER, { snap: named }), 'ask @omar'))).toEqual(['Pages: Rota'])
    expect(shown(paletteItems(at(OWNER, { snap: named }), '](user:'))).toEqual([])
  })

  it('lists live pages before archived ones, those it names first, then the newest saved', () => {
    const snap = docsWorld(OWNER)
    const at_ = (n: number, title: string, content: string, updated: string, archived = false) => {
      snap.docs[uid(n)] = {
        ...doc(n, null, null, title, content, `p${n}`),
        updated_at: updated,
        archived_at: archived ? '2026-12-07T10:00:00Z' : null,
      }
    }
    at_(501, 'Seeds', 'Garden seeds', '2026-12-08T10:00:00Z')
    at_(502, 'Old garden', '', '2026-12-01T10:00:00Z')
    at_(503, 'Garden plan', '', '2026-12-05T10:00:00Z')
    at_(504, 'Garden shed', '', '2026-12-09T10:00:00Z', true)
    at_(505, 'Tools', 'for the garden', '2026-12-09T10:00:00Z', true)
    at_(506, 'Garden gate', '', '2026-12-05T10:00:00Z')
    expect(shown(paletteItems(at(OWNER, { snap }), 'garden'))).toEqual([
      'Pages: Garden plan',
      'Pages: Garden gate',
      'Pages: Old garden',
      'Pages: Seeds',
      'Pages: Garden shed (archived)',
    ])
    expect(paletteItems(at(OWNER, { snap }), 'garden')[0]).toMatchObject({ kind: 'page', page: snap.docs[uid(503)] })
  })

  it('asks the server for messages once two characters are typed', () => {
    expect(messageQuery('')).toBeNull()
    expect(messageQuery(' a\u00a0')).toBeNull()
    expect(messageQuery('😀'), 'one character, in two UTF-16 units').toBeNull()
    expect(messageQuery('ab')).toBe('ab')
    expect(messageQuery('  hello there\n')).toBe('hello there')
    expect(messageQuery('مر')).toBe('مر')
  })

  it('shows each message found on one line: where, who, and its text with mentions as chips say them', () => {
    const snap = chatWorld(OWNER)
    snap.people[uid(OWNER)] = { ...snap.people[uid(OWNER)]!, name: 'Maya O.' }
    snap.docs[uid(400)] = doc(400, WEB, null, 'دليل الفريق', '', 'a')
    const said = message(
      GENERAL,
      7,
      MEMBER,
      `Ask @[Maya Owner](user:${uid(OWNER)})  about\n\nthe @WEB-1 and @SEC-9  thing, ` +
        `@[دليل الفريق](doc:${uid(400)}) or @[Plans](doc:${uid(401)}), \`@WEB-2\` @[Ex](user:${uid(77)})`,
    )
    const dm = message(DM_OWNER_MEMBER, 3, OWNER, 'see you')
    const gone = { ...message(GENERAL, 8, MEMBER, 'deleted one'), deleted_at: '2026-12-05T10:00:00Z' }
    const hidden = message(999, 1, MEMBER, 'in a channel not here')
    const stranger = message(LEADS, 2, 77, 'who wrote this?')
    const long = message(WEB_CHANNEL, 4, OWNER, `${'ب'.repeat(100)} ${'😀'.repeat(30)}`)
    // Each mention in its own direction (between U+2068 and U+2069): a name's `@` stays at its start.
    const own = (text: string) => `\u2068${text}\u2069`
    expect(shown(messageItems(snap, [said, dm, gone, hidden, stranger, long]))).toEqual([
      `Messages: #general · Omar Member: Ask ${own('@Maya O.')} about the ${own('@WEB-1')} and ` +
        `${own('@Hidden work item')} thing, ${own('@دليل الفريق')} or ${own('@Hidden page')}, \`@WEB-2\` ${own('@Ex')}`,
      'Messages: Omar Member · Maya O.: see you',
      'Messages: #leads · Someone: who wrote this?',
      `Messages: #web · Maya O.: ${'ب'.repeat(100)} ${'😀'.repeat(19)}`,
    ])
    expect(messageItems(snap, [said])[0]).toMatchObject({ kind: 'message', message: said })
  })
})
