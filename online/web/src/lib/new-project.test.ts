import { describe, expect, it } from 'vitest'
import { MEMBER, OWNER, project, uid, world } from './state/fixtures'
import { KEY_RULE } from './state/rules'
import { createProject, emptyKey, keyNote } from './new-project'

describe('New project', () => {
  it('makes the key from the name when it is left empty, one no project here uses', () => {
    const snap = world(OWNER)
    expect(emptyKey(snap, 'Mobile App', null)).toBe('MA')
    expect(emptyKey(snap, '  Mobile App ', null)).toBe('MA')
    expect(emptyKey(snap, 'Webshop', null), 'WEB is taken').toBe('WEB2')
    expect(emptyKey(snap, 'Second', null), 'SEC is taken').toBe('SEC2')
    expect(emptyKey(snap, 'مشروع', null), 'no letters to make one from').toBe('PRJ')
  })

  it("takes the server's key for the name when it has come: it knows every project's key", () => {
    const snap = world(OWNER)
    expect(emptyKey(snap, 'Mobile App', { name: 'Mobile App', key: 'MA3' })).toBe('MA3')
    expect(emptyKey(snap, ' Mobile App ', { name: 'Mobile App', key: 'MA3' }), 'the same name trimmed').toBe('MA3')
    expect(emptyKey(snap, 'Mobile Apps', { name: 'Mobile App', key: 'MA3' }), 'for another name').toBe('MA')
    // A project made since the server answered took it.
    expect(emptyKey(snap, 'Webshop', { name: 'Webshop', key: 'WEB' })).toBe('WEB2')
  })

  it('says which key an empty key field gives', () => {
    expect(keyNote('Mobile App', 'MA')).toBe('Leave empty to use MA.')
    expect(keyNote('  ', 'PRJ')).toBe('Leave empty to use a key made from the name.')
  })

  it('makes the project with the key typed, or the one an empty field gives', () => {
    const snap = world(OWNER)
    const id = uid(500)
    expect(createProject(snap, { name: ' Mobile App ', key: '', visibility: 'open' }, id, 'MA')).toEqual({
      op: {
        type: 'CreateProject',
        project: { id, name: 'Mobile App', key: 'MA', visibility: 'open', color: 'teal' },
      },
    })
    expect(createProject(snap, { name: 'Mobile App', key: ' app2 ', visibility: 'private' }, id, 'MA')).toEqual({
      op: {
        type: 'CreateProject',
        project: { id, name: 'Mobile App', key: 'APP2', visibility: 'private', color: 'teal' },
      },
    })
  })

  it('gives the next project color in turn, as the server does', () => {
    const snap = world(MEMBER)
    const made = (s: typeof snap) => createProject(s, { name: 'Next', key: '', visibility: 'open' }, uid(500), 'NEX')
    const color = (s: typeof snap) => {
      const result = made(s)
      return 'op' in result && result.op.type === 'CreateProject' ? result.op.project.color : null
    }
    // Two projects here: the third color. Eight colors go round.
    expect(color(snap)).toBe('teal')
    const more = { ...snap, projects: { ...snap.projects } }
    for (let n = 0; n < 6; n++) more.projects[uid(600 + n)] = project(600 + n, `P${n}`, `P${n}`, 'open', `c${n}`)
    expect(color(more)).toBe('indigo')
  })

  it('says what is wrong instead: no name, a key that breaks the rule, a key in use', () => {
    const snap = world(OWNER)
    const id = uid(500)
    const form = (name: string, key: string) => ({ name, key, visibility: 'open' as const })
    expect(createProject(snap, form('  ', ''), id, 'PRJ')).toEqual({ error: 'A project needs a name.' })
    expect(createProject(snap, form('Mobile', '1APP'), id, 'MOB')).toEqual({ error: KEY_RULE })
    expect(createProject(snap, form('Mobile', 'MOBILE'), id, 'MOB')).toEqual({ error: KEY_RULE })
    expect(createProject(snap, form('Mobile', 'M-1'), id, 'MOB')).toEqual({ error: KEY_RULE })
    expect(createProject(snap, form('Mobile', 'web'), id, 'MOB')).toEqual({
      error: 'Another project already uses the key WEB.',
    })
  })
})
