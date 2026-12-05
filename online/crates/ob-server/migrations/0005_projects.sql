-- Projects, their members, lanes, labels and modules.
CREATE TABLE project (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspace (id) ON DELETE CASCADE,
    key text NOT NULL CHECK (key ~ '^[A-Z][A-Z0-9]{0,4}$'),
    name text NOT NULL CHECK (btrim(name) <> ''),
    notes text NOT NULL DEFAULT '',
    icon text NOT NULL DEFAULT 'folder',
    color text NOT NULL DEFAULT 'indigo',
    theme jsonb NOT NULL DEFAULT '{}',
    visibility text NOT NULL DEFAULT 'open' CHECK (visibility IN ('open', 'private')),
    position text COLLATE "C" NOT NULL,
    next_number bigint NOT NULL DEFAULT 1 CHECK (next_number >= 1),
    created_by uuid REFERENCES app_user (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    archived_at timestamptz,
    search_norm text NOT NULL DEFAULT '',
    UNIQUE (workspace_id, key),
    UNIQUE (workspace_id, id)
);
CREATE UNIQUE INDEX project_position ON project (workspace_id, position);
CREATE INDEX project_search ON project USING gin (search_norm gin_trgm_ops);

CREATE TABLE project_member (
    workspace_id uuid NOT NULL,
    project_id uuid NOT NULL,
    user_id uuid NOT NULL,
    role text NOT NULL CHECK (role IN ('manager', 'editor', 'viewer')),
    added_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (project_id, user_id),
    FOREIGN KEY (workspace_id, project_id) REFERENCES project (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, user_id) REFERENCES workspace_member (workspace_id, user_id) ON DELETE CASCADE
);
CREATE INDEX project_member_user ON project_member (user_id);

CREATE TABLE invite_project (
    workspace_id uuid NOT NULL,
    invite_id uuid NOT NULL,
    project_id uuid NOT NULL,
    role text NOT NULL CHECK (role IN ('manager', 'editor', 'viewer')),
    PRIMARY KEY (invite_id, project_id),
    FOREIGN KEY (workspace_id, invite_id) REFERENCES invite (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, project_id) REFERENCES project (workspace_id, id) ON DELETE CASCADE
);

CREATE TABLE lane (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES project (id) ON DELETE CASCADE,
    name text NOT NULL CHECK (btrim(name) <> ''),
    status text NOT NULL CHECK (status IN ('backlog', 'todo', 'doing', 'done')),
    position text COLLATE "C" NOT NULL,
    UNIQUE (project_id, id)
);
-- At most one backlog per project.
CREATE UNIQUE INDEX lane_position ON lane (project_id, position);
CREATE UNIQUE INDEX lane_one_backlog ON lane (project_id) WHERE status = 'backlog';

CREATE TABLE label (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES project (id) ON DELETE CASCADE,
    name text NOT NULL CHECK (btrim(name) <> ''),
    color text NOT NULL DEFAULT 'gray',
    position text COLLATE "C" NOT NULL,
    UNIQUE (project_id, id)
);
CREATE UNIQUE INDEX label_position ON label (project_id, position);

CREATE TABLE module (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES project (id) ON DELETE CASCADE,
    name text NOT NULL CHECK (btrim(name) <> ''),
    description text NOT NULL DEFAULT '',
    position text COLLATE "C" NOT NULL,
    search_norm text NOT NULL DEFAULT '',
    UNIQUE (project_id, id)
);
CREATE UNIQUE INDEX module_position ON module (project_id, position);
CREATE INDEX module_search ON module USING gin (search_norm gin_trgm_ops);
