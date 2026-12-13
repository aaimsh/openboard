import { describe, expect, it } from 'vitest'
import { FILE_LIMIT, fileText, putFile, refused, sizeText, upload, uploadPath } from './files'
import { scan } from './state/chat-rules'
import type { FileRecord } from './types/FileRecord'

const id = '67e55044-10b1-426f-9247-bb680e5fe0c8'
const record = (name: string, image: boolean): FileRecord => ({
  id,
  name,
  content_type: image ? 'image/png' : 'application/octet-stream',
  size: 10,
  image,
  project_id: null,
  channel_id: null,
  uploaded_by: null,
  created_at: '2026-12-13T10:00:00Z',
})

describe('files put in text', () => {
  it('are written as the mentions the server reads', () => {
    expect(fileText(record('shot.png', true))).toBe(`@[shot.png](image:${id})`)
    expect(fileText(record('r [v2].pdf', false))).toBe(`@[r v2.pdf](file:${id})`)
    expect(scan(fileText(record('صورة.png', true)))[0]!.mention).toEqual({
      kind: 'file',
      id,
      name: 'صورة.png',
      image: true,
    })
    expect(putFile(record('a.pdf', false))).toEqual({ kind: 'file', id, label: 'a.pdf' })
  })

  it('go where they were put', () => {
    expect(uploadPath('w', 'a b.png', { project: 'p' })).toBe('/api/v1/workspaces/w/files?name=a+b.png&project=p')
    expect(uploadPath('w', 'x', { channel: 'c' })).toBe('/api/v1/workspaces/w/files?name=x&channel=c')
    expect(uploadPath('w', 'x', {})).toBe('/api/v1/workspaces/w/files?name=x')
  })

  it('are refused when empty or too large, before sending', () => {
    expect(refused({ name: 'a', size: 0 })).toBe('“a” is empty.')
    expect(refused({ name: 'a', size: FILE_LIMIT })).toBeNull()
    expect(refused({ name: 'big.mov', size: FILE_LIMIT + 1 })).toBe('“big.mov” is 25 MB; files can be at most 25 MB.')
    expect(sizeText(512)).toBe('512 B')
    expect(sizeText(3.44 * 1024)).toBe('3.4 KB')
    expect(sizeText(12 * 1024 * 1024)).toBe('12 MB')
  })

  it('say why the server refused them', async () => {
    const answer = (status: number, body: string) => async () => new Response(body, { status })
    const file = new File(['x'], 'a.png')
    await expect(upload('w', file, {}, answer(413, ''))).rejects.toThrow('“a.png” is larger than the server takes.')
    await expect(
      upload('w', file, {}, answer(403, '{"error":{"code":"forbidden","message":"Archived."}}')),
    ).rejects.toThrow('Archived.')
    await expect(upload('w', file, {}, async () => Promise.reject(new Error('down')))).rejects.toThrow("Can't reach")
    const sent = await upload('w', file, { project: 'p' }, answer(201, JSON.stringify(record('a.png', true))))
    expect(sent.image).toBe(true)
  })
})
