-- The ordered event log. seq is per workspace, gapless and in commit order: every mutating
-- transaction raises workspace.event_seq as its last write and inserts its events with those numbers.
CREATE TABLE event (
    workspace_id uuid NOT NULL REFERENCES workspace (id) ON DELETE CASCADE,
    seq bigint NOT NULL CHECK (seq > 0),
    at timestamptz NOT NULL DEFAULT now(),
    actor_id uuid,
    -- all: every member; staff: owner, admins and members; admins: owner and admins;
    -- project, channel, user: those who can see scope_id.
    scope text NOT NULL CHECK (scope IN ('all', 'staff', 'admins', 'project', 'channel', 'user')),
    scope_id uuid,
    kind text NOT NULL,
    data jsonb NOT NULL DEFAULT '{}',
    PRIMARY KEY (workspace_id, seq),
    CHECK ((scope IN ('all', 'staff', 'admins')) = (scope_id IS NULL))
);
CREATE INDEX event_at ON event (at);
