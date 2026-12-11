import { describe, expect, it } from 'vitest'
import {
  defaultSettings,
  hiddenNote,
  isDark,
  PAGE_COLORS,
  readSettings,
  SETTINGS_KEY,
  SettingsStore,
  themeColor,
  type Settings,
} from './settings'

/** A browser's storage, in memory; `broken` throws as a browser does when its storage is off. */
class FakeStorage {
  items = new Map<string, string>()
  broken = false
  getItem(key: string): string | null {
    if (this.broken) throw new DOMException('The operation is insecure.', 'SecurityError')
    return this.items.get(key) ?? null
  }
  setItem(key: string, value: string): void {
    if (this.broken) throw new DOMException('The quota has been exceeded.', 'QuotaExceededError')
    this.items.set(key, value)
  }
}

describe('this browser’s settings', () => {
  it('start as the plan names them', () => {
    const s = defaultSettings()
    expect(s.layout).toBe('kanban')
    expect(s.card).toEqual({ type_and_id: true, priority: true, labels: true, due_date: true, module: true })
    expect(s.backlog_column).toBe(true)
    expect(s.density).toBe('comfortable')
    expect(s.done_window).toBe('all')
    expect([s.launch, s.last_project]).toEqual(['home', null])
    expect(s.new_items, 'the Mac app’s and the prototype’s').toBe('bottom')
    expect([s.appearance, s.accent, s.project_themes]).toEqual(['system', 'indigo', 'window'])
    expect(defaultSettings(), 'each a new copy').not.toBe(s)
  })

  it('are kept in the browser and read back', () => {
    const storage = new FakeStorage()
    expect(new SettingsStore(storage).settings, 'nothing kept yet: the defaults').toEqual(defaultSettings())
    const store = new SettingsStore(storage)
    const changed: Settings = {
      ...defaultSettings(),
      layout: 'list',
      card: { ...defaultSettings().card, labels: false },
      backlog_column: false,
      density: 'compact',
      done_window: 'month',
      launch: 'last_project',
      last_project: '00000000-0000-0000-0000-000000000064',
      new_items: 'top',
      appearance: 'dark',
      accent: 'teal',
      project_themes: 'off',
    }
    store.set(changed)
    expect(JSON.parse(storage.items.get(SETTINGS_KEY)!)).toEqual(changed)
    expect(new SettingsStore(storage).settings, 'another tab, or the next visit').toEqual(changed)
  })

  it('take the default for a value that is missing or not understood', () => {
    const s = readSettings(
      JSON.stringify({
        layout: 'list',
        density: 'roomy',
        accent: 7,
        card: { labels: false, module: 'no', due_date: 0 },
        backlog_column: 0,
        done_window: 'month',
        appearance: null,
        last_project: 'not an id',
        from_a_newer_app: true,
      }),
    )
    expect(s.layout).toBe('list')
    expect(s.density).toBe('comfortable')
    expect(s.accent).toBe('indigo')
    expect(s.card.labels).toBe(false)
    expect(s.card.module && s.card.due_date && s.card.type_and_id, 'the card’s other fields keep theirs').toBe(true)
    expect(s.done_window).toBe('month')
    expect(s.appearance).toBe('system')
    expect(s.last_project).toBeNull()
    expect(s.backlog_column).toBe(true)
    expect(s, 'nothing else comes along').not.toHaveProperty('from_a_newer_app')
    // Text that isn't JSON, or JSON that isn't settings: the defaults.
    for (const kept of [null, '{ not json', '[]', '"list"', 'null', '{"card": [true]}']) {
      expect(readSettings(kept), String(kept)).toEqual(defaultSettings())
    }
    // A name of a value the object has anyway, not its own: not taken.
    expect(readSettings('{"layout": "toString"}').layout).toBe('kanban')
  })

  it('still work where the browser keeps nothing, for this visit', () => {
    const storage = new FakeStorage()
    storage.broken = true
    const store = new SettingsStore(storage)
    expect(store.settings).toEqual(defaultSettings())
    store.set({ ...store.settings, density: 'compact' })
    expect(store.settings.density, 'kept in the page meanwhile').toBe('compact')
    expect(new SettingsStore(null).settings, 'no storage at all').toEqual(defaultSettings())
  })

  it('tell whoever listens about each change, and changes made in another tab', () => {
    const storage = new FakeStorage()
    const store = new SettingsStore(storage)
    const seen: string[] = []
    const stop = store.listen((s) => seen.push(s.layout))
    store.set({ ...store.settings, layout: 'list' })
    // Another tab of this browser keeps new settings: this one reads them when told.
    storage.items.set(SETTINGS_KEY, JSON.stringify({ ...store.settings, layout: 'kanban', accent: 'pink' }))
    store.reread()
    expect(seen).toEqual(['list', 'kanban'])
    expect(store.settings.accent).toBe('pink')
    stop()
    store.set({ ...store.settings, layout: 'list' })
    expect(seen, 'not after it stopped listening').toEqual(['list', 'kanban'])
  })

  it('say under a Done lane how much its window hides', () => {
    expect(hiddenNote(4, 'month')).toBe('4 older hidden · last 30 days shown')
    expect(hiddenNote(1, 'week')).toBe('1 older hidden · last 7 days shown')
  })

  it('follow the system’s light or dark when set to System, and not otherwise', () => {
    expect([isDark('system', true), isDark('system', false)]).toEqual([true, false])
    expect(isDark('light', true)).toBe(false)
    expect(isDark('dark', false)).toBe(true)
  })

  it('give the page’s theme color as its background, light or dark as Appearance draws it', () => {
    // scripts/icons.test.ts checks these are app.css's.
    expect(PAGE_COLORS).toEqual({ light: '#ffffff', dark: '#1c1c1f' })
    // While the system is light, then while it is dark.
    expect([themeColor('system', false), themeColor('system', true)]).toEqual(['#ffffff', '#1c1c1f'])
    expect([themeColor('light', false), themeColor('light', true)]).toEqual(['#ffffff', '#ffffff'])
    expect([themeColor('dark', false), themeColor('dark', true)]).toEqual(['#1c1c1f', '#1c1c1f'])
  })
})
