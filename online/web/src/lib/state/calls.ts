// Requests whose answer the page needs, not only "accepted" (ob_client::calls): a new invite or
// reset link (shown once: the server keeps only its hash), the audit log, the person's sessions,
// a new password, messages found or mentioning a work item or a page, a page's history, an import
// and what it brought, the person's API tokens (a new one's secret shown once too). Nothing is
// shown before the answer, so they don't go through the store's changes shown at once; the live
// session sends them in the same queue as the changes, so an invite naming a project made a moment
// ago arrives after that project, and a search finds the message just sent.
import type { AuditEntry } from '../types/AuditEntry'
import type { ImportSummary } from '../types/ImportSummary'
import type { InviteProjectRecord } from '../types/InviteProjectRecord'
import type { MessageRecord } from '../types/MessageRecord'
import type { JsonValue } from '../types/serde_json/JsonValue'
import type { Snapshot } from '../types/Snapshot'
import type { TokenScope } from '../types/TokenScope'
import type { Visibility } from '../types/Visibility'
import type { WorkspaceRole } from '../types/WorkspaceRole'
import { isolated } from './text'

/** How many audit rows one request reads. */
export const AUDIT_PAGE = 100

export type Call =
  | { type: 'CreateInvite'; role: WorkspaceRole; projects: InviteProjectRecord[]; max_uses: number }
  /** A one-time password reset link for someone (the owner and admins). */
  | { type: 'ResetLink'; user: string }
  /** Audit rows older than `before`, newest first; the newest without it. */
  | { type: 'Audit'; before: number | null }
  /** The signed-in person's sessions. */
  | { type: 'Sessions' }
  | { type: 'EndSession'; id: string }
  | { type: 'ChangePassword'; current: string; new: string }
  /** Messages with every word of `q`, in channels this person can see (Cmd-K's Messages). */
  | { type: 'Search'; q: string }
  /** The messages that mention a work item, newest first (its "Mentioned in"). */
  | { type: 'TaskMentions'; task: string }
  /** A page's revisions, newest first (its History). */
  | { type: 'DocRevisions'; doc: string }
  /** The messages that mention a page, in channels this person can see (its "Mentioned in"). */
  | { type: 'DocMentions'; doc: string }
  /** An OpenBoard export file into the workspace (the owner and admins): merged with its projects,
   * or replacing them all; new projects open to every member or private. The answer is an
   * `ImportSummary`, and every page of the workspace reloads. */
  | { type: 'Import'; mode: ImportMode; visibility: Visibility; file: JsonValue }
  /** The person's API tokens in the workspace that aren't revoked, newest first. */
  | { type: 'ApiTokens' }
  /** A new API token for the person, in the workspace. The answer, a `MadeApiToken`, carries its
   * secret this once. `expires_in_days` null: it never expires. */
  | { type: 'MakeApiToken'; name: string; scope: TokenScope; expires_in_days: number | null }
  /** Ends one of the person's API tokens at once. */
  | { type: 'RevokeApiToken'; id: string }
  /** A work item's comments, oldest first. */
  | { type: 'Comments'; task: string }
  /** A comment on a work item, with the id it shows under at once. The answer is the comment. */
  | { type: 'PostComment'; task: string; id: string; body: string }
  /** One's own comment, its text changed. The answer is the comment. */
  | { type: 'EditComment'; id: string; body: string }
  /** One's own comment deleted: it keeps its place, without its text. */
  | { type: 'DeleteComment'; id: string }
  /** The comments that mention a work item, newest first (its "Mentioned in"). */
  | { type: 'TaskCommentMentions'; task: string }
  /** The comments that mention a page, newest first (its "Mentioned in"). */
  | { type: 'DocCommentMentions'; doc: string }

/** What an import does with the workspace's projects. */
export type ImportMode = 'merge' | 'replace'

/** A request, relative to `/api/v1`. */
export interface CallRequest {
  method: 'GET' | 'POST' | 'PATCH' | 'DELETE'
  path: string
  body?: unknown
}

/** The request that makes `call` in workspace `ws`. */
export function callRequest(call: Call, ws: string): CallRequest {
  switch (call.type) {
    case 'CreateInvite':
      return {
        method: 'POST',
        path: `/workspaces/${ws}/invites`,
        body: { role: call.role, projects: call.projects, max_uses: call.max_uses },
      }
    case 'ResetLink':
      return { method: 'POST', path: `/workspaces/${ws}/members/${call.user}/password-reset` }
    case 'Audit': {
      const before = call.before === null ? '' : `&before=${call.before}`
      return { method: 'GET', path: `/workspaces/${ws}/audit?limit=${AUDIT_PAGE}${before}` }
    }
    case 'Sessions':
      return { method: 'GET', path: '/me/sessions' }
    case 'EndSession':
      return { method: 'DELETE', path: `/me/sessions/${call.id}` }
    case 'ChangePassword':
      return {
        method: 'POST',
        path: '/me/password',
        body: { current_password: call.current, new_password: call.new },
      }
    case 'Search':
      // The server finds projects, work items and modules too, which the page finds itself: one work
      // item is the fewest it sends.
      return { method: 'GET', path: `/workspaces/${ws}/search?q=${encodeURIComponent(call.q)}&limit=1` }
    case 'TaskMentions':
      return { method: 'GET', path: `/tasks/${call.task}/mentions` }
    case 'DocRevisions':
      return { method: 'GET', path: `/docs/${call.doc}/revisions` }
    case 'DocMentions':
      return { method: 'GET', path: `/docs/${call.doc}/mentions` }
    case 'Import':
      return {
        method: 'POST',
        path: `/workspaces/${ws}/import?mode=${call.mode}&visibility=${call.visibility}`,
        body: call.file,
      }
    case 'ApiTokens':
      return { method: 'GET', path: `/workspaces/${ws}/api-tokens` }
    case 'MakeApiToken':
      // `null` is "never"; a missing one would be the server's default.
      return {
        method: 'POST',
        path: `/workspaces/${ws}/api-tokens`,
        body: { name: call.name, scope: call.scope, expires_in_days: call.expires_in_days },
      }
    case 'RevokeApiToken':
      return { method: 'DELETE', path: `/workspaces/${ws}/api-tokens/${call.id}` }
    case 'Comments':
      return { method: 'GET', path: `/tasks/${call.task}/comments` }
    case 'PostComment':
      return { method: 'POST', path: `/tasks/${call.task}/comments`, body: { id: call.id, body: call.body } }
    case 'EditComment':
      return { method: 'PATCH', path: `/comments/${call.id}`, body: { body: call.body } }
    case 'DeleteComment':
      return { method: 'DELETE', path: `/comments/${call.id}` }
    case 'TaskCommentMentions':
      return { method: 'GET', path: `/tasks/${call.task}/comment-mentions` }
    case 'DocCommentMentions':
      return { method: 'GET', path: `/docs/${call.doc}/comment-mentions` }
  }
}

/** What a search answers that the page reads: the messages found, newest first. (The server builds
 * it in its search service, which doesn't export its type.) */
export interface SearchAnswer {
  messages: MessageRecord[]
}

/** The answer to an invite or a reset link: the token, shown once. The server builds it with
 * json!, so its type is written here. */
export interface MadeLink {
  token: string
  expires_at: string
}

/** The link someone opens to join: `<server>/join#TOKEN`. */
export function inviteLink(server: string, token: string): string {
  return `${server.replace(/\/+$/, '')}/join#${token}`
}

/** The link someone opens to choose a new password: `<server>/join#reset-TOKEN`. */
export function resetLink(server: string, token: string): string {
  return `${server.replace(/\/+$/, '')}/join#reset-${token}`
}

type Json = { [key: string]: JsonValue | undefined }

/** A record by id; nothing for an id that isn't one (a row's target can be any text). */
function find<T>(table: Record<string, T>, id: string): T | undefined {
  return Object.hasOwn(table, id) ? table[id] : undefined
}

function plural(n: number, one: string, many: string): string {
  return `${n} ${n === 1 ? one : many}`
}

/** An import's answer in words: what came in, and what was left out. */
export function importText(s: ImportSummary): string {
  const were = (n: number) => `${n} ${n === 1 ? 'was' : 'were'}`
  let text = `Imported ${plural(s.projects, 'project', 'projects')} and ${plural(s.tasks, 'work item', 'work items')}.`
  if (s.skipped_cycles > 0) text += ` Cycles aren't part of OpenBoard Online: ${were(s.skipped_cycles)} left out.`
  if (s.skipped_pins > 0) {
    text += ` ${plural(s.skipped_pins, 'pin', 'pins')} ${s.skipped_pins === 1 ? 'was' : 'were'} left out.`
  }
  if (s.renumbered > 0) {
    const numbers = s.renumbered === 1 ? 'a new number: its was' : 'new numbers: theirs were'
    text += ` ${plural(s.renumbered, 'work item', 'work items')} got ${numbers} taken.`
  }
  return text
}

/** An audit row in words, with names as they are now (a deleted project by its name then). */
export function auditText(row: AuditEntry, snap: Snapshot): string {
  const d: Json = row.data !== null && typeof row.data === 'object' && !Array.isArray(row.data) ? row.data : {}
  const s = (key: string) => {
    const v = d[key]
    return typeof v === 'string' ? v : ''
  }
  const n = (key: string) => {
    const v = d[key]
    return typeof v === 'number' && Number.isSafeInteger(v) && v >= 0 ? v : 0
  }
  // Names are isolated, so one in Arabic keeps the words and numbers after it in their place.
  const person = (id: JsonValue | undefined) => {
    const name = typeof id === 'string' ? find(snap.people, id)?.name : undefined
    return name === undefined ? 'someone' : isolated(name)
  }
  const target = person(row.target)
  const user = person(d.user_id)
  const project = () => {
    const name = find(snap.projects, row.target)?.name ?? (typeof d.name === 'string' ? d.name : undefined)
    return name === undefined ? 'a deleted project' : isolated(name)
  }
  switch (row.action) {
    case 'workspace.setup':
      return 'Set up the workspace'
    case 'workspace.renamed':
      return `Renamed the workspace to ${isolated(s('name'))}`
    case 'workspace.ownership':
      return `Made ${target} the owner`
    case 'workspace.import': {
      const projects = plural(n('projects'), 'project', 'projects')
      return `Imported ${projects} and ${plural(n('tasks'), 'work item', 'work items')} (${row.target})`
    }
    case 'member.role':
      return `Changed ${target} from ${s('from')} to ${s('role')}`
    case 'member.deactivated':
      return `Deactivated ${target}; ${plural(n('unassigned'), 'open task', 'open tasks')} unassigned`
    case 'member.reactivated':
      return `Reactivated ${target}`
    case 'password_reset.created':
      return `Created a password reset link for ${target}`
    case 'invite.created': {
      const projects = Array.isArray(d.projects) ? d.projects : []
      const keys = projects.flatMap((p) => {
        const key = p !== null && typeof p === 'object' && !Array.isArray(p) ? p.key : undefined
        return typeof key === 'string' ? [key] : []
      })
      const role = s('role')
      const named = keys.length === 0 ? 'no projects' : keys.join(', ')
      return `Created ${role === 'admin' ? 'an' : 'a'} ${role} invite (${named})`
    }
    case 'invite.revoked':
      return 'Revoked an invite link'
    case 'invite.accepted':
      return `Joined as ${s('role')} with invite from ${person(d.invited_by)}`
    case 'project.visibility':
      return `Made ${project()} ${s('visibility')}`
    case 'project.member_set':
      return typeof d.from === 'string'
        ? `Set ${user} to ${s('role')} on ${project()}`
        : `Added ${user} to ${project()} as ${s('role')}`
    case 'project.member_removed':
      return `Removed ${user} from ${project()}`
    case 'project.deleted':
      return `Deleted the project ${isolated(s('name'))} (${s('key')})`
    case 'api_token.created': {
      const scope = s('scope') === 'write' ? 'read and change' : 'read only'
      return `Created the API token “${isolated(s('name'))}” (${scope})`
    }
    case 'api_token.revoked':
      return `Revoked the API token “${isolated(s('name'))}”`
    default:
      return row.action
  }
}
