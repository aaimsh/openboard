-- Chat (M4): channels, the people in private channels and direct messages, read marks, messages
-- and the people they mention.
CREATE TABLE channel (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspace (id) ON DELETE CASCADE,
    kind text NOT NULL CHECK (kind IN ('public', 'private', 'project', 'dm')),
    -- A project's channel: its key in lower case. A direct message has none.
    name text NOT NULL DEFAULT '',
    topic text NOT NULL DEFAULT '',
    project_id uuid,
    -- The pair of people in a direct message, lower id first (ob_shared::chat::dm_key).
    dm_key text,
    created_by uuid REFERENCES app_user (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    -- The seq of the newest message; messages count up from 1 in each channel.
    message_seq bigint NOT NULL DEFAULT 0 CHECK (message_seq >= 0),
    UNIQUE (workspace_id, id),
    FOREIGN KEY (workspace_id, project_id) REFERENCES project (workspace_id, id) ON DELETE CASCADE,
    CHECK ((kind = 'project') = (project_id IS NOT NULL)),
    CHECK ((kind = 'dm') = (dm_key IS NOT NULL)),
    CHECK (kind = 'dm' OR btrim(name) <> '')
);
CREATE UNIQUE INDEX channel_one_per_project ON channel (project_id) WHERE project_id IS NOT NULL;
CREATE UNIQUE INDEX channel_one_per_pair ON channel (workspace_id, dm_key) WHERE dm_key IS NOT NULL;

-- Membership lets people into private channels and direct messages, and only those.
CREATE TABLE channel_member (
    workspace_id uuid NOT NULL,
    channel_id uuid NOT NULL,
    user_id uuid NOT NULL,
    added_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (channel_id, user_id),
    FOREIGN KEY (workspace_id, channel_id) REFERENCES channel (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, user_id) REFERENCES workspace_member (workspace_id, user_id) ON DELETE CASCADE
);
CREATE INDEX channel_member_user ON channel_member (user_id);

CREATE FUNCTION ob_channel_member_kind() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM channel WHERE id = NEW.channel_id AND kind IN ('private', 'dm')) THEN
        RAISE EXCEPTION 'only private channels and direct messages have members' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER channel_member_kind BEFORE INSERT OR UPDATE ON channel_member
    FOR EACH ROW EXECUTE FUNCTION ob_channel_member_kind();

-- How far each person has read each channel. Reading never grants access.
CREATE TABLE channel_read (
    workspace_id uuid NOT NULL,
    channel_id uuid NOT NULL,
    user_id uuid NOT NULL,
    last_read_seq bigint NOT NULL DEFAULT 0 CHECK (last_read_seq >= 0),
    PRIMARY KEY (channel_id, user_id),
    FOREIGN KEY (workspace_id, channel_id) REFERENCES channel (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, user_id) REFERENCES workspace_member (workspace_id, user_id) ON DELETE CASCADE
);

CREATE TABLE message (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL,
    channel_id uuid NOT NULL,
    seq bigint NOT NULL CHECK (seq > 0),
    author_id uuid NOT NULL REFERENCES app_user (id),
    body text NOT NULL,
    body_norm text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now(),
    edited_at timestamptz,
    deleted_at timestamptz,
    UNIQUE (channel_id, seq),
    UNIQUE (channel_id, id),
    FOREIGN KEY (workspace_id, channel_id) REFERENCES channel (workspace_id, id) ON DELETE CASCADE,
    -- A deleted message keeps its place and author, not its text.
    CHECK (deleted_at IS NULL OR (body = '' AND body_norm = ''))
);
CREATE INDEX message_search ON message USING gin (body_norm gin_trgm_ops);

-- The people a message mentions (person mentions only count toward the @ badge).
CREATE TABLE message_mention (
    channel_id uuid NOT NULL,
    message_id uuid NOT NULL,
    user_id uuid NOT NULL REFERENCES app_user (id),
    PRIMARY KEY (message_id, user_id),
    FOREIGN KEY (channel_id, message_id) REFERENCES message (channel_id, id) ON DELETE CASCADE
);
CREATE INDEX message_mention_user ON message_mention (user_id, channel_id);

-- Every project has its own channel, named after its key, with the project's name as its topic.
CREATE FUNCTION ob_project_channel() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        INSERT INTO channel (id, workspace_id, kind, name, topic, project_id, created_by, created_at)
        VALUES (gen_random_uuid(), NEW.workspace_id, 'project', lower(NEW.key), NEW.name, NEW.id, NEW.created_by,
                NEW.created_at);
    ELSIF NEW.key IS DISTINCT FROM OLD.key OR NEW.name IS DISTINCT FROM OLD.name THEN
        UPDATE channel SET name = lower(NEW.key), topic = NEW.name WHERE project_id = NEW.id;
    END IF;
    RETURN NULL;
END $$;
CREATE TRIGGER project_channel AFTER INSERT OR UPDATE OF key, name ON project
    FOR EACH ROW EXECUTE FUNCTION ob_project_channel();

INSERT INTO channel (id, workspace_id, kind, name, topic, project_id, created_by, created_at)
SELECT gen_random_uuid(), p.workspace_id, 'project', lower(p.key), p.name, p.id, p.created_by, p.created_at
FROM project p;

-- The SQL twin of ob_shared::access::channel_visible. A test checks they agree on every combination.
CREATE FUNCTION ob_channel_visible(ws_role text, deactivated boolean, kind text, member boolean, project_level text)
RETURNS boolean LANGUAGE sql IMMUTABLE AS $$
    SELECT CASE
        WHEN deactivated THEN false
        WHEN kind = 'public' THEN ws_role <> 'guest'
        WHEN kind = 'project' THEN project_level <> 'none'
        WHEN kind IN ('private', 'dm') THEN member
        ELSE false
    END
$$;

-- The channels a person can see in a workspace.
CREATE FUNCTION ob_visible_channels(ws uuid, uid uuid)
RETURNS TABLE (channel_id uuid) LANGUAGE sql STABLE AS $$
    SELECT c.id
    FROM channel c
    JOIN workspace_member m ON m.workspace_id = c.workspace_id AND m.user_id = uid
    LEFT JOIN channel_member cm ON cm.channel_id = c.id AND cm.user_id = uid
    LEFT JOIN ob_visible_projects(ws, uid) vp ON vp.project_id = c.project_id
    WHERE c.workspace_id = ws
      AND ob_channel_visible(m.role, m.deactivated_at IS NOT NULL, c.kind, cm.user_id IS NOT NULL,
                             coalesce(vp.level, 'none'))
$$;

-- The people a person can see: everyone for owner, admins and members; for a guest, the owner, the
-- admins, themselves, the people who can see one of the guest's projects, and the people in the
-- guest's private channels and direct messages.
CREATE OR REPLACE FUNCTION ob_visible_people(ws uuid, uid uuid)
RETURNS SETOF uuid LANGUAGE sql STABLE AS $$
    SELECT other.user_id
    FROM workspace_member me
    JOIN workspace_member other ON other.workspace_id = me.workspace_id
    WHERE me.workspace_id = ws AND me.user_id = uid AND me.deactivated_at IS NULL
      AND (
        me.role <> 'guest'
        OR other.role IN ('owner', 'admin')
        OR other.user_id = uid
        OR EXISTS (
            SELECT 1
            FROM ob_visible_projects(ws, uid) vp
            JOIN project p ON p.id = vp.project_id
            LEFT JOIN project_member opm ON opm.project_id = p.id AND opm.user_id = other.user_id
            WHERE ob_project_level(other.role, false, opm.role, p.visibility, false) <> 'none'
        )
        OR EXISTS (
            SELECT 1
            FROM channel_member mine
            JOIN channel_member theirs ON theirs.channel_id = mine.channel_id
            WHERE mine.workspace_id = ws AND mine.user_id = uid AND theirs.user_id = other.user_id
        )
      )
$$;
