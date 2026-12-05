-- People, workspaces and membership.
CREATE TABLE app_user (
    id uuid PRIMARY KEY,
    email text NOT NULL CHECK (btrim(email) <> ''),
    email_norm text NOT NULL UNIQUE,
    name text NOT NULL CHECK (btrim(name) <> ''),
    password_hash text NOT NULL,
    color text NOT NULL DEFAULT 'blue',
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE workspace (
    id uuid PRIMARY KEY,
    name text NOT NULL CHECK (btrim(name) <> ''),
    slug text NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9][a-z0-9-]{0,62}$'),
    -- Raised by every mutating transaction as its last write: the event log's head.
    event_seq bigint NOT NULL DEFAULT 0 CHECK (event_seq >= 0),
    settings jsonb NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE workspace_member (
    workspace_id uuid NOT NULL REFERENCES workspace (id) ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES app_user (id),
    role text NOT NULL CHECK (role IN ('owner', 'admin', 'member', 'guest')),
    deactivated_at timestamptz,
    joined_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (workspace_id, user_id),
    CONSTRAINT owner_is_active CHECK (role <> 'owner' OR deactivated_at IS NULL)
);

-- One owner per workspace.
CREATE UNIQUE INDEX workspace_member_one_owner ON workspace_member (workspace_id) WHERE role = 'owner';
CREATE INDEX workspace_member_user ON workspace_member (user_id);
