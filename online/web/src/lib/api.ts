// The server's API, under /api/v1: JSON in and out. The browser's sign-in is a cookie its scripts
// can't read, which the browser sends by itself; nothing here ever holds a token.

export const APP_VERSION = __APP_VERSION__

/** What the server says went wrong: `{"error": {"code", "message", "field"?, "details"?}}`. A
 * request that never reached the server has status 0. */
export class ApiError extends Error {
  readonly status: number
  readonly code: string
  readonly field: string | undefined
  /** More about it, for the code that handles it (a notes conflict carries the saved notes). */
  readonly details: unknown

  constructor(status: number, code: string, message: string, field?: string, details: unknown = null) {
    super(message)
    this.status = status
    this.code = code
    this.field = field
    this.details = details
  }

  /** Nobody is signed in in this browser (or the session ended). */
  get signedOut(): boolean {
    return this.status === 401
  }
}

type Fetch = (input: string, init: RequestInit) => Promise<Response>
type ErrorBody = { error?: { code?: unknown; message?: unknown; field?: unknown; details?: unknown } }

/** An answer, and for a change the seq of the event it wrote (`x-ob-seq`), if it wrote one. */
export interface Answer<T> {
  data: T
  seq: number | null
}

/** How a request goes: `keepalive` ones outlive the page that sent them (the browser takes them
 * only up to 64 KiB). */
export interface SendOptions {
  keepalive?: boolean
}

export async function api<T>(method: string, path: string, body?: unknown, fetcher: Fetch = fetch): Promise<T> {
  return (await send<T>(method, path, body, fetcher)).data
}

export async function send<T>(
  method: string,
  path: string,
  body?: unknown,
  fetcher: Fetch = fetch,
  options: SendOptions = {},
): Promise<Answer<T>> {
  const headers: Record<string, string> = { 'x-ob-client': APP_VERSION }
  if (body !== undefined) headers['content-type'] = 'application/json'
  let response: Response
  try {
    response = await fetcher(`/api/v1${path}`, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      credentials: 'same-origin',
      ...(options.keepalive === true ? { keepalive: true } : {}),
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
    const error = (data as ErrorBody | undefined)?.error
    const code = typeof error?.code === 'string' ? error.code : `http_${response.status}`
    const message =
      typeof error?.message === 'string' ? error.message : `The server answered ${response.status}. Try again.`
    const field = typeof error?.field === 'string' ? error.field : undefined
    throw new ApiError(response.status, code, message, field, error?.details ?? null)
  }
  const seq = Number(response.headers.get('x-ob-seq') ?? Number.NaN)
  return { data: data as T, seq: Number.isSafeInteger(seq) ? seq : null }
}
