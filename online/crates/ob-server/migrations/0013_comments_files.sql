-- Comments on work items, and files put in the workspace (images shown in text, other files linked
-- to from it).

CREATE TABLE comment (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL,
    project_id uuid NOT NULL,
    task_id uuid NOT NULL,
    author_id uuid NOT NULL REFERENCES app_user (id),
    body text NOT NULL,
    body_norm text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now(),
    edited_at timestamptz,
    deleted_at timestamptz,
    FOREIGN KEY (workspace_id, project_id) REFERENCES project (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (project_id, task_id) REFERENCES task (project_id, id) ON DELETE CASCADE,
    -- A deleted comment keeps its place and author, not its text.
    CHECK (deleted_at IS NULL OR (body = '' AND body_norm = ''))
);
CREATE INDEX comment_task ON comment (task_id, created_at);
CREATE INDEX comment_search ON comment USING gin (body_norm gin_trgm_ops);

-- An edit or deletion rewrites the earlier events of its comment, as a message's do (0010).
CREATE INDEX event_comment ON event (workspace_id, scope_id, (data->>'id')) WHERE kind LIKE 'comment.%';

-- A file is kept where it was put: a project (its work items, their comments, its pages and its
-- channel), a channel, or neither (the workspace's pages). Whoever can see that place reads it.
-- The bytes are in the database, so a backup of the database has them.
CREATE TABLE file (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspace (id) ON DELETE CASCADE,
    project_id uuid,
    channel_id uuid,
    name text NOT NULL CHECK (btrim(name) <> ''),
    content_type text NOT NULL,
    size bigint NOT NULL CHECK (size >= 0),
    image boolean NOT NULL DEFAULT false,
    data bytea NOT NULL,
    uploaded_by uuid REFERENCES app_user (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (workspace_id, project_id) REFERENCES project (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, channel_id) REFERENCES channel (workspace_id, id) ON DELETE CASCADE,
    CHECK (project_id IS NULL OR channel_id IS NULL)
);
-- Images and most files are compressed already.
ALTER TABLE file ALTER COLUMN data SET STORAGE EXTERNAL;
CREATE INDEX file_project ON file (project_id) WHERE project_id IS NOT NULL;
CREATE INDEX file_channel ON file (channel_id) WHERE channel_id IS NOT NULL;
