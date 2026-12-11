import { describe, expect, it } from 'vitest'
import { ApiError } from './api'
import { IMPORT_LIMIT, ImportJob, readExport, sizeRefusal, tooLarge, unreadable } from './import.svelte'
import type { Call } from './state/calls'
import type { ImportSummary } from './types/ImportSummary'
import type { JsonValue } from './types/serde_json/JsonValue'

const SUMMARY: ImportSummary = {
  projects: 1,
  lanes: 4,
  labels: 0,
  modules: 0,
  tasks: 2,
  history: 2,
  pins: 0,
  skipped_cycles: 0,
  skipped_pins: 0,
  renumbered: 0,
}

/** A job whose calls wait until answered, and the toasts it shows. */
function job(file: JsonValue = { projects: [] }) {
  const calls: { call: Call; answer: (s: ImportSummary) => void; refuse: (e: unknown) => void }[] = []
  const toasts: string[] = []
  const made = new ImportJob(
    'Export.json',
    file,
    (call) =>
      new Promise<ImportSummary>((answer, refuse) => {
        calls.push({ call, answer, refuse })
      }),
    (text) => toasts.push(text),
  )
  return { job: made, calls, toasts }
}

/** Lets the answer's handling run. */
const settled = () => new Promise((done) => setTimeout(done, 0))

describe('importing an export file', () => {
  it('takes a file that reads as an export, up to what the server takes', () => {
    expect(readExport('Export.json', '{"projects": [], "tasks": []}')).toEqual({ file: { projects: [], tasks: [] } })
    // The file's name is isolated in the sentence (FSI, PDI), so an Arabic one keeps what follows it
    // in place.
    for (const text of ['Buy milk', '', '[]', 'null', '12', '"text"', '{"projects": ']) {
      expect(readExport('notes.txt', text), text).toEqual({
        refusal: "“\u2068notes.txt\u2069” isn't an OpenBoard export file.",
      })
    }
    expect(unreadable('ملاحظات.json')).toBe("“\u2068ملاحظات.json\u2069” couldn't be read.")
    // What is sent is the file's JSON, which must be at most the server's limit, in bytes (é is two).
    expect(tooLarge({ a: 'é' }, 10)).toBe(false)
    expect(tooLarge({ a: 'éé' }, 10)).toBe(true)
    expect(IMPORT_LIMIT).toBe(20 * 1024 * 1024)
    const sized = (n: number) => `{"a": "${'x'.repeat(n - '{"a":""}'.length)}"}`
    expect(readExport('big.json', sized(IMPORT_LIMIT))).toHaveProperty('file')
    expect(readExport('big.json', sized(IMPORT_LIMIT + 1))).toEqual({
      refusal: '“\u2068big.json\u2069” is too large to import: the server takes files of up to 20 MB.',
    })
    // A file can be larger than what is sent (spaces, line breaks), but not five times larger: it
    // isn't read then.
    expect(sizeRefusal('big.json', 5 * IMPORT_LIMIT)).toBeNull()
    expect(sizeRefusal('big.json', 5 * IMPORT_LIMIT + 1)).toBe(
      '“\u2068big.json\u2069” is too large to import: the server takes files of up to 20 MB.',
    )
  })

  it('merges at once, not twice while on its way, and shows what came in', async () => {
    const { job: j, calls } = job()
    expect([j.step, j.visibility, j.error, j.done]).toEqual(['choose', 'open', null, null])
    j.visibility = 'private'
    void j.send('merge')
    expect(j.step).toBe('sending')
    void j.send('merge')
    expect(calls.map((c) => c.call)).toEqual([
      { type: 'Import', mode: 'merge', visibility: 'private', file: { projects: [] } },
    ])
    calls[0]!.answer(SUMMARY)
    await settled()
    expect([j.step, j.done]).toEqual(['done', 'Imported 1 project and 2 work items.'])
    // Done is done.
    void j.send('merge')
    j.ask('confirm-replace')
    expect([calls.length, j.step]).toEqual([1, 'done'])
  })

  it('replaces every project only once asked again, and Go Back returns to the choice', async () => {
    const { job: j, calls } = job()
    void j.send('replace')
    expect(calls).toEqual([])
    j.ask('confirm-replace')
    expect(j.step).toBe('confirm-replace')
    void j.send('merge')
    expect(calls).toEqual([])
    j.ask('choose')
    expect(j.step).toBe('choose')
    j.ask('confirm-replace')
    void j.send('replace')
    expect(calls.map((c) => c.call)).toEqual([
      { type: 'Import', mode: 'replace', visibility: 'open', file: { projects: [] } },
    ])
    // Not while it is on its way.
    j.ask('choose')
    expect(j.step).toBe('sending')
  })

  it('shows a refusal in the dialog, which stays to try again', async () => {
    const { job: j, calls, toasts } = job()
    void j.send('merge')
    calls[0]!.refuse(new ApiError(422, 'import_invalid', 'The file has no projects list.'))
    await settled()
    expect([j.step, j.error]).toEqual(['choose', 'The file has no projects list.'])
    // Sent again, the refusal goes meanwhile.
    void j.send('merge')
    expect([j.step, j.error]).toEqual(['sending', null])
    calls[1]!.refuse(new ApiError(422, 'import_invalid', 'The file has no projects list.'))
    await settled()
    j.ask('confirm-replace')
    expect(j.error).toBeNull()
    void j.send('replace')
    expect(j.error).toBeNull()
    calls[2]!.refuse(new ApiError(0, 'offline', "Can't reach the server. Check the connection and try again."))
    await settled()
    expect([j.step, j.error]).toEqual(['choose', "Can't reach the server. Check the connection and try again."])
    expect(toasts).toEqual([])
  })

  it('says what came in as a toast once the dialog is closed, a refusal too', async () => {
    const { job: j, calls, toasts } = job()
    void j.send('merge')
    j.close()
    calls[0]!.answer({ ...SUMMARY, projects: 2, tasks: 5, skipped_cycles: 1 })
    await settled()
    expect(toasts).toEqual([
      "Imported 2 projects and 5 work items. Cycles aren't part of OpenBoard Online: 1 was left out.",
    ])
    const second = job()
    void second.job.send('merge')
    second.job.close()
    second.calls[0]!.refuse(new ApiError(403, 'forbidden', 'Only the owner and admins can do that.'))
    await settled()
    expect(second.toasts).toEqual(['Only the owner and admins can do that.'])
    // Closed before it was sent, it sends nothing.
    const third = job()
    third.job.close()
    void third.job.send('merge')
    expect(third.calls).toEqual([])
  })
})
