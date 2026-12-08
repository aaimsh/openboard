// Who is signed in: `GET /api/v1/me`, and what signing in answers (without a token: the browser
// keeps the session in its cookie).

export interface User {
  id: string
  email: string
  name: string
  color: string
}

export interface WorkspaceRef {
  id: string
  name: string
  slug: string
  role: 'owner' | 'admin' | 'member' | 'guest'
}

export interface Me {
  user: User
  workspaces: WorkspaceRef[]
}
