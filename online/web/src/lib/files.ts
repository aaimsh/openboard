// Files put in text (images shown, other files linked to): sent to the server, which keeps each
// where it was put (a project, a channel, or the workspace's pages) for whoever can see that place,
// and answers what to write in the text (`@[name](image:<id>)`, `@[name](file:<id>)`).
import { APP_VERSION, ApiError } from './api'
import { fileMention } from './state/chat-rules'
import type { FileRecord } from './types/FileRecord'

/** The largest file the server takes unless it says otherwise (`/meta`'s `file_limit`). */
export const FILE_LIMIT = 25 * 1024 * 1024

/** Where a file goes: a project's (its work items, comments and pages), a channel's, or the
 * workspace's pages (neither). */
export interface FilePlace {
  project?: string | null
  channel?: string | null
}

/** A file as text writes it, and as the editor puts it in. */
export interface PutFile {
  kind: 'image' | 'file'
  id: string
  label: string
}

/** What a file sent becomes in the editor. */
export function putFile(file: FileRecord): PutFile {
  return { kind: file.image ? 'image' : 'file', id: file.id, label: file.name.replace(/[[\]\n]/g, '') }
}

/** What a file sent becomes in stored text. */
export function fileText(file: FileRecord): string {
  return fileMention(file.id, file.name, file.image)
}

/** A size as people read it: 512 B, 3.4 KB, 12 MB. */
export function sizeText(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  const kb = bytes / 1024
  if (kb < 1024) return `${kb < 10 ? kb.toFixed(1) : Math.round(kb)} KB`
  const mb = kb / 1024
  return `${mb < 10 ? mb.toFixed(1) : Math.round(mb)} MB`
}

/** Why a file can't be sent before trying: empty, or larger than the server takes. */
export function refused(file: { name: string; size: number }, limit = FILE_LIMIT): string | null {
  if (file.size === 0) return `“${file.name}” is empty.`
  if (file.size > limit) return `“${file.name}” is ${sizeText(file.size)}; files can be at most ${sizeText(limit)}.`
  return null
}

/** The address a file is sent to. */
export function uploadPath(ws: string, name: string, place: FilePlace): string {
  const q = new URLSearchParams({ name })
  if (place.project) q.set('project', place.project)
  else if (place.channel) q.set('channel', place.channel)
  return `/api/v1/workspaces/${ws}/files?${q.toString()}`
}

type Fetch = (input: string, init: RequestInit) => Promise<Response>

/** Sends `file` to the workspace, at `place`; the server's answer, or why it refused. */
export async function upload(ws: string, file: File, place: FilePlace, fetcher: Fetch = fetch): Promise<FileRecord> {
  let response: Response
  try {
    response = await fetcher(uploadPath(ws, file.name || 'file', place), {
      method: 'POST',
      headers: { 'x-ob-client': APP_VERSION, 'content-type': 'application/octet-stream' },
      body: file,
      credentials: 'same-origin',
    })
  } catch {
    throw new ApiError(0, 'offline', "Can't reach the server. Check the connection and try again.")
  }
  const text = await response.text()
  let data: unknown
  try {
    data = text ? JSON.parse(text) : undefined
  } catch {
    data = undefined
  }
  if (!response.ok) {
    const error = (data as { error?: { code?: unknown; message?: unknown } } | undefined)?.error
    const message =
      response.status === 413
        ? `“${file.name}” is larger than the server takes.`
        : typeof error?.message === 'string'
          ? error.message
          : `The server answered ${response.status}. Try again.`
    throw new ApiError(response.status, typeof error?.code === 'string' ? error.code : `http_${response.status}`, message)
  }
  return data as FileRecord
}
