// What the shell says: the greeting, dates, and the state of the connection, in M2's words.
import type { Conn } from './state/store'

export function greeting(hour: number): string {
  return hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening'
}

export function firstName(name: string): string {
  return name.trim().split(/\s+/)[0] ?? ''
}

const MONTHS = [
  'January',
  'February',
  'March',
  'April',
  'May',
  'June',
  'July',
  'August',
  'September',
  'October',
  'November',
  'December',
]
const DAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday']

/** `YYYY-MM-DD` as its parts; the day of the week counted in UTC, where the date can't shift. */
function parts(date: string) {
  const [year, month, day] = date.split('-').map(Number) as [number, number, number]
  const weekday = DAYS[new Date(Date.UTC(year, month - 1, day)).getUTCDay()]!
  return { year, month: MONTHS[month - 1]!, day, weekday }
}

/** "Tuesday, December 8, 2026" (Home). */
export function longDate(date: string): string {
  const { year, month, day, weekday } = parts(date)
  return `${weekday}, ${month} ${day}, ${year}`
}

/** "Dec 5" (due dates). */
export function shortDate(date: string): string {
  const { month, day } = parts(date)
  return `${month.slice(0, 3)} ${day}`
}

const CONNECTION: Readonly<Record<Conn, string>> = {
  live: 'Connected',
  connecting: 'Connecting',
  offline: 'Offline',
  'signed-out': 'Signed out',
}

/** The connection, next to the person's name. */
export function connection(conn: Conn): string {
  return CONNECTION[conn]
}

const OLD = 'Showing what you saw last; nothing can be changed until the connection is back.'

/** The line above the page while it isn't live, or null. Before anything is shown the page says
 * it is loading; signed out, sign-in says so. */
export function banner(conn: Conn, loaded: boolean, seconds: number | null): string | null {
  const retry = seconds === null ? '' : `Retrying in ${seconds} s.`
  switch (conn) {
    case 'connecting':
      return loaded ? `Reconnecting… ${OLD}` : null
    case 'offline':
      return [loaded ? `Disconnected. ${OLD}` : 'Disconnected.', retry].filter((s) => s !== '').join(' ')
    case 'live':
    case 'signed-out':
      return null
  }
}

/** Whole seconds until `at`, rounded up, and at least one: the countdown shows 1 until it tries. */
export function secondsLeft(at: number, now: number): number {
  return Math.max(1, Math.ceil((at - now) / 1000))
}
