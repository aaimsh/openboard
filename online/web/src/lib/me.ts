// Who is signed in. `GET /api/v1/me` answers a person and their workspaces (built in the server
// with json!, so typed here); signing in answers the same, plus a token only when no cookie was
// asked for. User and WorkspaceRef come from the Rust types (scripts/web-types.sh).
import type { User } from './types/User'
import type { WorkspaceRef } from './types/WorkspaceRef'

export type { User, WorkspaceRef }

export interface Me {
  user: User
  workspaces: WorkspaceRef[]
}
