-- Work items, their labels, history and pins. A task's status is its lane's status.
CREATE TABLE task (
    id uuid PRIMARY KEY,
    project_id uuid NOT NULL REFERENCES project (id) ON DELETE CASCADE,
    lane_id uuid NOT NULL,
    number bigint NOT NULL CHECK (number > 0),
    title text NOT NULL CHECK (btrim(title) <> ''),
    notes text NOT NULL DEFAULT '',
    notes_version bigint NOT NULL DEFAULT 0,
    kind text NOT NULL DEFAULT 'task' CHECK (kind IN ('task', 'bug', 'feature', 'improvement')),
    priority text NOT NULL DEFAULT 'none' CHECK (priority IN ('none', 'low', 'medium', 'high', 'urgent')),
    due_date date,
    position text COLLATE "C" NOT NULL,
    module_id uuid,
    assignee_id uuid REFERENCES app_user (id),
    created_by uuid REFERENCES app_user (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    completed_at timestamptz,
    archived_at timestamptz,
    search_norm text NOT NULL DEFAULT '',
    UNIQUE (project_id, number),
    UNIQUE (project_id, id),
    -- A task's lane and module belong to its project. A lane with tasks cannot be deleted.
    FOREIGN KEY (project_id, lane_id) REFERENCES lane (project_id, id),
    FOREIGN KEY (project_id, module_id) REFERENCES module (project_id, id) ON DELETE SET NULL (module_id)
);
-- Positions are unique in a lane, so lane order is total.
CREATE UNIQUE INDEX task_lane_position ON task (lane_id, position);
CREATE INDEX task_assignee ON task (assignee_id) WHERE assignee_id IS NOT NULL;
CREATE INDEX task_search ON task USING gin (search_norm gin_trgm_ops);

CREATE TABLE task_label (
    project_id uuid NOT NULL,
    task_id uuid NOT NULL,
    label_id uuid NOT NULL,
    PRIMARY KEY (task_id, label_id),
    FOREIGN KEY (project_id, task_id) REFERENCES task (project_id, id) ON DELETE CASCADE,
    FOREIGN KEY (project_id, label_id) REFERENCES label (project_id, id) ON DELETE CASCADE
);

CREATE TABLE task_change (
    id bigserial PRIMARY KEY,
    task_id uuid NOT NULL REFERENCES task (id) ON DELETE CASCADE,
    actor_id uuid REFERENCES app_user (id),
    at timestamptz NOT NULL DEFAULT now(),
    field text NOT NULL,
    old_value text NOT NULL DEFAULT '',
    new_value text NOT NULL DEFAULT ''
);
CREATE INDEX task_change_task ON task_change (task_id, id);

CREATE TABLE pin (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL,
    user_id uuid NOT NULL,
    project_id uuid NOT NULL,
    kind text NOT NULL CHECK (kind IN ('task', 'module')),
    task_id uuid,
    module_id uuid,
    position text COLLATE "C" NOT NULL,
    FOREIGN KEY (workspace_id, user_id) REFERENCES workspace_member (workspace_id, user_id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, project_id) REFERENCES project (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (project_id, task_id) REFERENCES task (project_id, id) ON DELETE CASCADE,
    FOREIGN KEY (project_id, module_id) REFERENCES module (project_id, id) ON DELETE CASCADE,
    CHECK ((kind = 'task') = (task_id IS NOT NULL) AND (kind = 'module') = (module_id IS NOT NULL)),
    UNIQUE (user_id, task_id),
    UNIQUE (user_id, module_id)
);
CREATE UNIQUE INDEX pin_position ON pin (user_id, project_id, position);
