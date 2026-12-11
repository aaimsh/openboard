import { describe, expect, it } from 'vitest'
import { canChangeLook, keyExample, projectDialogStays, settingsPatch, type SettingsForm } from './project-settings'
import { GUEST, MEMBER, OWNER, SECRET, uid, VIEWER, WEB, world } from './state/fixtures'
import { KEY_RULE } from './state/rules'

const as = { name: 'Website', key: 'WEB', notes: '', icon: 'folder' }
const form = (change: Partial<SettingsForm>): SettingsForm => ({ ...as, ...change })

describe('Project Settings', () => {
  it('sends only what changed, and nothing when nothing did', () => {
    const snap = world(OWNER)
    expect(settingsPatch(snap, uid(WEB), form({}), as)).toEqual({ patch: {} })
    expect(settingsPatch(snap, uid(WEB), form({ name: '  Site  ', key: ' web ' }), as), 'the name trimmed').toEqual({
      patch: { name: 'Site' },
    })
    expect(settingsPatch(snap, uid(WEB), form({ name: ' Website ', key: 'web' }), as), 'spaces and case').toEqual({
      patch: {},
    })
    expect(settingsPatch(snap, uid(WEB), form({ key: 'site', notes: ' For the site.\n', icon: '🚀' }), as)).toEqual({
      patch: { key: 'SITE', notes: ' For the site.\n', icon: '🚀' },
    })
    expect(settingsPatch(snap, uid(WEB), form({ icon: '' }), as), 'the trash clears the icon').toEqual({
      patch: { icon: '' },
    })
  })

  it('refuses an empty name, a key that isn’t one, and a key another project has, naming the field', () => {
    const snap = world(OWNER)
    expect(settingsPatch(snap, uid(WEB), form({ name: '   ' }), as)).toEqual({
      fault: 'name',
      why: 'A project needs a name.',
    })
    for (const key of ['', '1AB', 'TOOLONG', 'W-B']) {
      expect(settingsPatch(snap, uid(WEB), form({ key }), as), key).toEqual({ fault: 'key', why: KEY_RULE })
    }
    expect(settingsPatch(snap, uid(WEB), form({ key: 'sec' }), as)).toEqual({
      fault: 'key',
      why: 'Another project already uses the key SEC.',
    })
    expect(settingsPatch(snap, 'gone', form({}), as)).toEqual({ fault: null, why: 'This project is gone.' })
    const secret = { name: 'Secret', key: 'SEC', notes: '', icon: 'folder' }
    expect(settingsPatch(snap, uid(SECRET), secret, secret)).toEqual({ patch: {} })
  })

  it('never undoes someone else’s change to a field the person left alone', () => {
    const snap = world(OWNER)
    // While the sheet was open, someone else changed the project.
    Object.assign(snap.projects[uid(WEB)]!, { name: 'Site', key: 'SITE', notes: 'Theirs.', icon: '🚀' })
    expect(settingsPatch(snap, uid(WEB), form({}), as)).toEqual({ patch: {} })
    expect(settingsPatch(snap, uid(WEB), form({ notes: 'Mine.' }), as)).toEqual({ patch: { notes: 'Mine.' } })
    // What the person changed is sent, unless the project has it already.
    expect(settingsPatch(snap, uid(WEB), form({ name: 'Web site', key: 'site', icon: '🚀' }), as)).toEqual({
      patch: { name: 'Web site' },
    })
    // A key left alone isn't checked: another project may have it now.
    snap.projects[uid(SECRET)]!.key = 'WEB'
    expect(settingsPatch(snap, uid(WEB), form({}), as)).toEqual({ patch: {} })
    expect(settingsPatch(snap, uid(WEB), form({ key: 'sec' }), as)).toEqual({ patch: { key: 'SEC' } })
  })

  it('shows how work items will look with the key typed', () => {
    expect(keyExample({ key: 'WEB' }, '')).toBe('Work items show as WEB-12')
    expect(keyExample({ key: 'WEB' }, ' site ')).toBe('Work items show as SITE-12')
  })

  it("lets only the project's managers change its look, an archived project's too", () => {
    expect(canChangeLook(world(OWNER), uid(WEB))).toBe(true)
    for (const who of [MEMBER, GUEST, VIEWER]) expect(canChangeLook(world(who), uid(WEB)), String(who)).toBe(false)
    const archived = world(OWNER)
    archived.projects[uid(WEB)]!.archived_at = '2026-12-06T10:00:00Z'
    expect(canChangeLook(archived, uid(WEB))).toBe(true)
  })

  it('closes its dialogs once the project is gone, or the person no longer manages it', () => {
    for (const kind of ['project-settings', 'change-icon', 'theme'] as const) {
      expect(projectDialogStays(world(OWNER), { kind, project: uid(WEB) }), kind).toBe(true)
      expect(projectDialogStays(world(OWNER), { kind, project: 'gone' }), kind).toBe(false)
      expect(projectDialogStays(world(MEMBER), { kind, project: uid(WEB) }), kind).toBe(false)
    }
    expect(projectDialogStays(world(MEMBER), { kind: 'new-project' }), 'other dialogs aren’t its business').toBe(true)
  })
})
