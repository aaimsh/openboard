// What this browser remembers about how the app looks and works: Settings and the board's Display
// menu (M6's `settings.json`, the Mac app's `Settings.swift`), kept in the browser's storage. A
// value that is missing or not understood takes its default, so what an older or newer app kept
// still opens.
import { DONE_WINDOW_TITLES, DONE_WINDOWS, type DoneWindow } from './state/query'

/** Work items as Kanban lanes, or as a list with a section per lane. */
export type Layout = 'kanban' | 'list'
export const LAYOUTS: readonly Layout[] = ['kanban', 'list']
export const LAYOUT_TITLES: Readonly<Record<Layout, string>> = { kanban: 'Kanban', list: 'List' }

export type Density = 'comfortable' | 'compact'
export const DENSITIES: readonly Density[] = ['comfortable', 'compact']
export const DENSITY_TITLES: Readonly<Record<Density, string>> = { comfortable: 'Comfortable', compact: 'Compact' }

/** What the page shows when the app opens at the workspace. */
export type Launch = 'home' | 'last_project'
export const LAUNCHES: readonly Launch[] = ['home', 'last_project']
export const LAUNCH_TITLES: Readonly<Record<Launch, string>> = { home: 'Home', last_project: 'Last viewed project' }

/** Where a new work item goes in its lane. */
export type NewItems = 'top' | 'bottom'
export const NEW_ITEMS: readonly NewItems[] = ['top', 'bottom']
export const NEW_ITEMS_TITLES: Readonly<Record<NewItems, string>> = {
  top: 'Top of the lane',
  bottom: 'Bottom of the lane',
}

/** Light or dark: as the system is, or chosen. */
export type Appearance = 'system' | 'light' | 'dark'
export const APPEARANCES: readonly Appearance[] = ['system', 'light', 'dark']
export const APPEARANCE_TITLES: Readonly<Record<Appearance, string>> = {
  system: 'System',
  light: 'Light',
  dark: 'Dark',
}

/** The color of buttons, selection and links. Indigo is the prototype's. */
export type Accent = 'indigo' | 'blue' | 'purple' | 'pink' | 'red' | 'orange' | 'green' | 'teal' | 'graphite'
export const ACCENTS: readonly Accent[] = [
  'indigo',
  'blue',
  'purple',
  'pink',
  'red',
  'orange',
  'green',
  'teal',
  'graphite',
]

export const ACCENT_TITLES: Readonly<Record<Accent, string>> = {
  indigo: 'Indigo',
  blue: 'Blue',
  purple: 'Purple',
  pink: 'Pink',
  red: 'Red',
  orange: 'Orange',
  green: 'Green',
  teal: 'Teal',
  graphite: 'Graphite',
}

/** Where the open project's theme shows (the Mac app's "Project theme"). */
export type ProjectThemes = 'window' | 'sidebar' | 'off'
export const PROJECT_THEMES: readonly ProjectThemes[] = ['window', 'sidebar', 'off']
export const PROJECT_THEMES_TITLES: Readonly<Record<ProjectThemes, string>> = {
  window: 'Sidebar and window',
  sidebar: 'Sidebar only',
  off: 'Off',
}

/** What a card shows besides its title (and its assignee, which always shows). */
export interface CardFields {
  type_and_id: boolean
  priority: boolean
  labels: boolean
  due_date: boolean
  module: boolean
}
export type CardField = keyof CardFields
export const CARD_FIELDS: readonly CardField[] = ['type_and_id', 'priority', 'labels', 'due_date', 'module']
export const CARD_FIELD_TITLES: Readonly<Record<CardField, string>> = {
  type_and_id: 'Type and ID',
  priority: 'Priority',
  labels: 'Labels',
  due_date: 'Due date',
  module: 'Module',
}

export interface Settings {
  layout: Layout
  card: CardFields
  /** The Backlog as the first Kanban column. */
  backlog_column: boolean
  density: Density
  done_window: DoneWindow
  launch: Launch
  /** The project viewed last, for "Open at launch: Last viewed project". */
  last_project: string | null
  new_items: NewItems
  appearance: Appearance
  accent: Accent
  project_themes: ProjectThemes
}

/** Where the settings are kept, in the browser's storage for this server. */
export const SETTINGS_KEY = 'openboard.settings'

/** The defaults (the plan's, M6): Kanban, every card field, the backlog column, Comfortable, all
 * finished work, Home at launch, new work items at the bottom, System, indigo, themes on the
 * sidebar and window. */
export function defaultSettings(): Settings {
  return {
    layout: 'kanban',
    card: { type_and_id: true, priority: true, labels: true, due_date: true, module: true },
    backlog_column: true,
    density: 'comfortable',
    done_window: 'all',
    launch: 'home',
    last_project: null,
    new_items: 'bottom',
    appearance: 'system',
    accent: 'indigo',
    project_themes: 'window',
  }
}

type Kept = { [key: string]: unknown }

function isKept(value: unknown): value is Kept {
  return typeof value === 'object' && value !== null
}

/** The value kept under `key` when it is one of `choices`, else `fallback`. */
function choice<T extends string>(kept: Kept, key: string, choices: readonly T[], fallback: T): T {
  return choices.find((c) => c === kept[key]) ?? fallback
}

function flag(kept: Kept, key: string, fallback: boolean): boolean {
  const value = kept[key]
  return typeof value === 'boolean' ? value : fallback
}

const ID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i

/** The settings in what the browser kept: each value that is there and understood, and the default
 * for the rest. */
export function readSettings(text: string | null): Settings {
  const s = defaultSettings()
  let kept: unknown = null
  try {
    kept = text === null ? null : JSON.parse(text)
  } catch {
    return s
  }
  if (!isKept(kept)) return s
  const card = isKept(kept.card) ? kept.card : {}
  const last = kept.last_project
  return {
    layout: choice(kept, 'layout', LAYOUTS, s.layout),
    card: {
      type_and_id: flag(card, 'type_and_id', s.card.type_and_id),
      priority: flag(card, 'priority', s.card.priority),
      labels: flag(card, 'labels', s.card.labels),
      due_date: flag(card, 'due_date', s.card.due_date),
      module: flag(card, 'module', s.card.module),
    },
    backlog_column: flag(kept, 'backlog_column', s.backlog_column),
    density: choice(kept, 'density', DENSITIES, s.density),
    done_window: choice(kept, 'done_window', DONE_WINDOWS, s.done_window),
    launch: choice(kept, 'launch', LAUNCHES, s.launch),
    last_project: typeof last === 'string' && ID.test(last) ? last : null,
    new_items: choice(kept, 'new_items', NEW_ITEMS, s.new_items),
    appearance: choice(kept, 'appearance', APPEARANCES, s.appearance),
    accent: choice(kept, 'accent', ACCENTS, s.accent),
    project_themes: choice(kept, 'project_themes', PROJECT_THEMES, s.project_themes),
  }
}

/** What a Done lane says under its cards when its window hides some: "4 older hidden · last 30 days
 * shown". */
export function hiddenNote(hidden: number, window: DoneWindow): string {
  return `${hidden} older hidden · ${DONE_WINDOW_TITLES[window].toLowerCase()} shown`
}

/** Whether the page draws dark, given whether the system is dark. */
export function isDark(appearance: Appearance, systemDark: boolean): boolean {
  return appearance === 'system' ? systemDark : appearance === 'dark'
}

/** The page's background, light and dark (app.css `--bg`). */
export const PAGE_COLORS = { light: '#ffffff', dark: '#1c1c1f' } as const

/** The page's theme color while the system is light or dark, which browsers color an installed
 * app's title bar with: its background, as Settings' Appearance draws it then. */
export function themeColor(appearance: Appearance, systemDark: boolean): string {
  return isDark(appearance, systemDark) ? PAGE_COLORS.dark : PAGE_COLORS.light
}

/** The storage a browser gives a page (`localStorage`), as far as the settings use it. */
export interface KeptStorage {
  getItem(key: string): string | null
  setItem(key: string, value: string): void
}

/** This browser's settings: read from its storage, kept there on each change, and read again when
 * another tab keeps new ones. Where the browser keeps nothing (storage turned off), they last for
 * the visit. */
export class SettingsStore {
  #storage: KeptStorage | null
  #settings: Settings
  #listeners = new Set<(s: Settings) => void>()

  constructor(storage: KeptStorage | null) {
    this.#storage = storage
    this.#settings = readSettings(this.#read())
  }

  get settings(): Settings {
    return this.#settings
  }

  /** Keeps `settings`, and tells whoever listens. */
  set(settings: Settings): void {
    this.#settings = settings
    try {
      this.#storage?.setItem(SETTINGS_KEY, JSON.stringify(settings))
    } catch {
      // Kept for this visit only.
    }
    this.#tell()
  }

  /** Reads the settings again, after another tab kept new ones; tells whoever listens if they
   * changed. */
  reread(): void {
    const now = readSettings(this.#read())
    if (JSON.stringify(now) === JSON.stringify(this.#settings)) return
    this.#settings = now
    this.#tell()
  }

  listen(f: (s: Settings) => void): () => void {
    this.#listeners.add(f)
    return () => this.#listeners.delete(f)
  }

  #read(): string | null {
    try {
      return this.#storage?.getItem(SETTINGS_KEY) ?? null
    } catch {
      return null
    }
  }

  #tell(): void {
    for (const f of this.#listeners) f(this.#settings)
  }
}
