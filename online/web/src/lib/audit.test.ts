// The audit log a page at a time (M3's ui.rs test the_audit_log_loads_when_opened_and_pages_back),
// and who each row names.
import { describe, expect, it } from 'vitest'
import { actor, auditCall, newAuditLog, withPage, type AuditLog } from './audit'
import { AUDIT_PAGE } from './state/calls'
import { MEMBER, OWNER, t0, uid, world } from './state/fixtures'
import type { AuditEntry } from './types/AuditEntry'

/** Rows with ids from `newest` down. */
function rows(newest: number, count: number): AuditEntry[] {
  return Array.from({ length: count }, (_, i) => ({
    id: newest - i,
    at: t0,
    actor_id: uid(OWNER),
    action: 'invite.revoked',
    target: '',
    data: {},
  }))
}

describe('the audit log', () => {
  it('reads the newest page, then one older page at a time until a page comes short', () => {
    let log: AuditLog = newAuditLog()
    expect(auditCall(log, true), 'nothing to read back from yet').toBeNull()
    const first = auditCall(log, false)!
    expect(first).toEqual({ type: 'Audit', before: null })
    log = { ...log, loading: true }
    expect(auditCall(log, true), 'one page at a time').toBeNull()
    expect(auditCall(log, false)).toBeNull()

    log = withPage(log, first, rows(500, AUDIT_PAGE))
    expect([log.rows.length, log.loading, log.more]).toEqual([100, false, true])
    const older = auditCall(log, true)!
    expect(older, 'before the oldest row read').toEqual({ type: 'Audit', before: 401 })
    log = withPage({ ...log, loading: true }, older, rows(400, 30))
    expect([log.rows.length, log.more]).toEqual([130, false])
    expect(log.rows.map((r) => r.id)).toEqual(Array.from({ length: 130 }, (_, i) => 500 - i))
  })

  it('starts over from the newest page, and a page clears a failure', () => {
    let log: AuditLog = { ...newAuditLog(), rows: rows(500, AUDIT_PAGE), more: true, failed: 'Offline' }
    log = withPage(log, { type: 'Audit', before: null }, rows(520, 3))
    expect(log).toEqual({ rows: rows(520, 3), loading: false, more: false, failed: null })
    // A full last page may be followed by an empty one: then nothing older shows.
    log = withPage({ ...newAuditLog(), rows: rows(100, AUDIT_PAGE) }, { type: 'Audit', before: 1 }, [])
    expect([log.rows.length, log.more]).toEqual([100, false])
  })

  it('names who did it as they are now', () => {
    const snap = world(OWNER)
    const row = rows(1, 1)[0]!
    expect(actor({ ...row, actor_id: uid(MEMBER) }, snap)).toBe(snap.people[uid(MEMBER)])
    expect(actor({ ...row, actor_id: null }, snap)).toBe('—')
    expect(actor({ ...row, actor_id: uid(999) }, snap)).toBe('someone')
    // A record's own keys only: an id can be any text.
    expect(actor({ ...row, actor_id: 'constructor' }, snap)).toBe('someone')
  })
})
