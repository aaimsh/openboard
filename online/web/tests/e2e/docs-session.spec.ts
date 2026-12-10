// Pages in the live session against a real server, as the web app runs them but without a page:
// two people's sessions (src/lib/session.ts and the store under it) on the workspace the browser
// tests use. M5's exit check, as ob-server's tests/client.rs ran it for the desktop app: what one
// person types reaches the other within 2 s, one person edits a page at a time, the text is saved
// after a pause and reaches the other as the page's text, and a save that crossed someone else's
// keeps both texts.
import { expect, test } from '@playwright/test'
import type { DocRecord } from '../../src/lib/types/DocRecord.ts'
import type { RevisionRecord } from '../../src/lib/types/RevisionRecord.ts'
import { call, owner } from './owner.ts'
import { OWNER } from './people.ts'
import { client, stopSessions } from './sessions.ts'
import { join } from './team.ts'

test.afterEach(stopSessions)

test('what one person types in a page reaches the other within 2 s, and a crossed save keeps both texts', async ({
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const dov = await join(o, playwright, baseURL!, { name: 'Dov Draftsman', email: 'dov.draftsman@example.com' })
  const doc = (await call<DocRecord>(o, 'POST', `/workspaces/${o.ws}/docs`, { title: 'Session handbook' })).id
  const a = await client(baseURL!, OWNER.email)
  const b = await client(baseURL!, dov.email)
  const content = (c: typeof a) => c.store.shown?.docs[doc]?.content

  // The owner types: Dov sees the text within two seconds, and who is typing it.
  expect(a.session.startEditing(doc)).toBe(true)
  const typed = '# Session handbook\n\nكيف نعمل'
  const started = performance.now()
  a.session.typeDoc(doc, typed)
  await expect.poll(() => b.store.liveText(doc, Date.now()), { timeout: 2000 }).toEqual({ user: a.id, content: typed })
  expect(performance.now() - started).toBeLessThan(2000)
  expect(b.session.startEditing(doc), 'one editor at a time').toBe(false)
  // It is saved after a pause, and reaches Dov as the page's text.
  await expect.poll(() => a.store.docEditing(doc)?.state(true)).toEqual({ kind: 'saved', version: 2 })
  await expect.poll(() => content(b)).toBe(typed)
  // The owner leaves the page: Dov may edit it.
  a.session.stopEditing(doc)
  await expect.poll(() => b.store.editor(doc, Date.now())).toBeNull()
  expect(b.store.liveText(doc, Date.now())).toBeUndefined()

  // A forced conflict: Dov types while offline; the owner saves meanwhile. Both texts are kept.
  expect(b.session.startEditing(doc)).toBe(true)
  b.net.offline = true
  b.session.networkLost()
  expect(b.store.conn).toBe('offline')
  const mine = `${typed}\n\nDov's line`
  b.session.typeDoc(doc, mine)
  const theirs = "# Session handbook\n\nThe owner's rewrite"
  await call(o, 'PUT', `/docs/${doc}/content`, { base_version: 2, content: theirs })
  b.net.offline = false
  b.session.retryNow()
  await expect.poll(() => b.store.notices.filter((n) => n.type === 'doc-conflict'), { timeout: 15_000 }).toHaveLength(1)
  const conflict = b.store.takeNotices().find((n) => n.type === 'doc-conflict')!
  expect(conflict).toEqual({ type: 'doc-conflict', doc, mine, theirs, theirsVersion: 3, by: a.id })
  await expect.poll(() => content(b), 'nothing changed on the server').toBe(theirs)
  // Dov keeps both, his below theirs.
  b.session.settleConflict(doc, 'both', mine, theirs, 3)
  const both = `${theirs}\n\n${mine}`
  await expect.poll(() => content(a)).toBe(both)
  await expect.poll(() => b.store.docEditing(doc)?.state(true)).toEqual({ kind: 'saved', version: 4 })
  const revisions = await call<RevisionRecord[]>(o, 'GET', `/docs/${doc}/revisions`)
  expect([revisions[0]!.actor_id, revisions[0]!.content]).toEqual([b.id, both])

  // Leaving saves what is left first, then lets the page go.
  b.session.typeDoc(doc, `${both}\n\nLast words.`)
  b.session.stopEditing(doc)
  await expect.poll(() => content(a)).toBe(`${both}\n\nLast words.`)
  await expect.poll(() => b.store.editingAny).toBe(false)
  await expect.poll(() => a.store.editor(doc, Date.now())).toBeNull()
})
