-- Docs (M5): pages in the workspace or in a project, nested, with their text, who is editing them
-- (one person at a time), and their revisions.
CREATE TABLE doc (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspace (id) ON DELETE CASCADE,
    -- A workspace page has none.
    project_id uuid,
    parent_id uuid,
    title text NOT NULL CHECK (btrim(title) <> ''),
    content text NOT NULL DEFAULT '',
    -- The folded title and text, for search (written by the server).
    search_text text NOT NULL DEFAULT '',
    -- Counts saves of the text; a save names the version it was based on.
    content_version bigint NOT NULL DEFAULT 1 CHECK (content_version > 0),
    -- Its place among the pages under the same parent.
    position text COLLATE "C" NOT NULL,
    archived_at timestamptz,
    -- Who is editing it, until when: only they can save it until then.
    editing_user_id uuid REFERENCES app_user (id),
    editing_until timestamptz,
    created_by uuid REFERENCES app_user (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_by uuid REFERENCES app_user (id),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (workspace_id, id),
    FOREIGN KEY (workspace_id, project_id) REFERENCES project (workspace_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, parent_id) REFERENCES doc (workspace_id, id),
    CHECK ((editing_user_id IS NULL) = (editing_until IS NULL)),
    CHECK (parent_id IS DISTINCT FROM id)
);
CREATE INDEX doc_place ON doc (workspace_id, project_id, parent_id);
CREATE INDEX doc_parent ON doc (parent_id);
CREATE INDEX doc_search ON doc USING gin (search_text gin_trgm_ops);

-- A page's parent is in the same place: the workspace, or the same project. (That no page is
-- below itself is checked in code, under a per-workspace lock.)
CREATE FUNCTION ob_doc_parent() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.parent_id IS NOT NULL AND NOT EXISTS (
        SELECT 1 FROM doc WHERE id = NEW.parent_id AND project_id IS NOT DISTINCT FROM NEW.project_id
    ) THEN
        RAISE EXCEPTION 'a page''s parent is in the same place' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER doc_parent BEFORE INSERT OR UPDATE OF parent_id, project_id ON doc
    FOR EACH ROW EXECUTE FUNCTION ob_doc_parent();

-- A page's text after a save; saves by one person close together fold into one revision.
CREATE TABLE doc_revision (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL,
    doc_id uuid NOT NULL,
    version bigint NOT NULL CHECK (version > 0),
    content text NOT NULL,
    actor_id uuid REFERENCES app_user (id),
    note text NOT NULL CHECK (note IN ('created', 'edited', 'restored')),
    at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (workspace_id, doc_id) REFERENCES doc (workspace_id, id) ON DELETE CASCADE
);
CREATE INDEX doc_revision_doc ON doc_revision (doc_id, at DESC);

-- The SQL twin of ob_shared::access::doc_level. A test checks they agree on every combination.
CREATE FUNCTION ob_doc_level(ws_role text, deactivated boolean, in_project boolean, project_level text,
                             project_archived boolean, archived boolean)
RETURNS text LANGUAGE sql IMMUTABLE AS $$
    SELECT CASE
        WHEN level <> 'none' AND (archived OR project_archived) THEN 'view'
        ELSE level
    END
    FROM (SELECT CASE
        WHEN deactivated THEN 'none'
        WHEN NOT in_project AND ws_role = 'guest' THEN 'none'
        WHEN NOT in_project THEN 'edit'
        WHEN project_level IN ('edit', 'manage') THEN 'edit'
        WHEN project_level = 'view' THEN 'view'
        ELSE 'none'
    END AS level) l
$$;

-- The pages a person can see in a workspace, with what they may do with each.
CREATE FUNCTION ob_visible_docs(ws uuid, uid uuid)
RETURNS TABLE (doc_id uuid, level text) LANGUAGE sql STABLE AS $$
    SELECT d.id, l.level
    FROM doc d
    JOIN workspace_member m ON m.workspace_id = d.workspace_id AND m.user_id = uid
    LEFT JOIN project p ON p.id = d.project_id
    LEFT JOIN ob_visible_projects(ws, uid) vp ON vp.project_id = d.project_id
    CROSS JOIN LATERAL (SELECT ob_doc_level(m.role, m.deactivated_at IS NOT NULL, d.project_id IS NOT NULL,
                                            coalesce(vp.level, 'none'), coalesce(p.archived_at IS NOT NULL, false),
                                            d.archived_at IS NOT NULL) AS level) l
    WHERE d.workspace_id = ws AND l.level <> 'none'
$$;
