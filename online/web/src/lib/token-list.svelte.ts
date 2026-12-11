// The person's API tokens in this workspace (M7's), kept by the signed-in page for Account and its
// dialogs: read each time Account opens, and changed by what the person does once the server
// answers. Small, since the page always has it; the rules and words are `tokens.ts`'s.
import { ApiError } from './api'
import type { Call } from './state/calls'
import type { MakeToken } from './tokens'
import type { ApiTokenRecord } from './types/ApiTokenRecord'
import type { MadeApiToken } from './types/MadeApiToken'

/** Asks the server, after the changes made before (the shell's `call`). */
type Caller = <T>(call: Call) => Promise<T>

/** The person's API tokens in this workspace, for Account: read each time it opens, and changed by
 * what the person does here once the server answers (a token made heads the list, one revoked
 * leaves it). */
export class Tokens {
  /** Those not revoked, newest first, expired ones too; null until read. */
  list = $state.raw<ApiTokenRecord[] | null>(null)
  /** Why the list couldn't be read, until it is read again. */
  failed = $state<string | null>(null)
  /** The tokens whose revoking is on its way. */
  revoking = $state.raw<string[]>([])
  readonly #call: Caller

  constructor(call: Caller) {
    this.#call = call
  }

  /** Reads the list again; what was read before shows meanwhile, and stays if it can't be read. */
  async read(): Promise<void> {
    try {
      this.list = await this.#call<ApiTokenRecord[]>({ type: 'ApiTokens' })
      this.failed = null
    } catch (e) {
      this.failed = e instanceof ApiError ? e.message : String(e)
    }
  }

  /** Makes a token: it heads the list, and its secret comes back this once. Fails with the server's
   * reason. */
  async make(call: MakeToken): Promise<MadeApiToken> {
    const made = await this.#call<MadeApiToken>(call)
    if (this.list !== null) this.list = [made.token, ...this.list.filter((t) => t.id !== made.token.id)]
    return made
  }

  /** Revokes a token. It leaves the list once the server has revoked it (true), or has said it was
   * gone already, revoked in another tab (false); otherwise it stays, and this fails with the
   * server's reason. */
  async revoke(id: string): Promise<boolean> {
    this.revoking = [...this.revoking, id]
    let revoked = true
    try {
      await this.#call<void>({ type: 'RevokeApiToken', id })
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 404)) throw e
      revoked = false
    } finally {
      this.revoking = this.revoking.filter((r) => r !== id)
    }
    if (this.list !== null) this.list = this.list.filter((t) => t.id !== id)
    return revoked
  }
}
