-- The SQL twin of ob_shared::access::project_level. A test checks they agree on every combination.
CREATE FUNCTION ob_project_level(ws_role text, deactivated boolean, project_role text, visibility text, archived boolean)
RETURNS text LANGUAGE sql IMMUTABLE AS $$
    SELECT CASE
        WHEN deactivated THEN 'none'
        WHEN level = 'edit' AND archived THEN 'view'
        ELSE level
    END
    FROM (SELECT CASE
        WHEN ws_role IN ('owner', 'admin') THEN 'manage'
        WHEN project_role = 'manager' THEN 'manage'
        WHEN project_role = 'editor' THEN 'edit'
        WHEN project_role = 'viewer' THEN 'view'
        WHEN ws_role = 'member' AND visibility = 'open' THEN 'edit'
        ELSE 'none'
    END AS level) l
$$;

CREATE FUNCTION ob_level_rank(level text) RETURNS integer LANGUAGE sql IMMUTABLE AS $$
    SELECT CASE level WHEN 'manage' THEN 3 WHEN 'edit' THEN 2 WHEN 'view' THEN 1 ELSE 0 END
$$;

-- The projects a person can see in a workspace, with their level.
CREATE FUNCTION ob_visible_projects(ws uuid, uid uuid)
RETURNS TABLE (project_id uuid, level text) LANGUAGE sql STABLE AS $$
    SELECT p.id, l.level
    FROM project p
    JOIN workspace_member m ON m.workspace_id = p.workspace_id AND m.user_id = uid
    LEFT JOIN project_member pm ON pm.project_id = p.id AND pm.user_id = uid
    CROSS JOIN LATERAL (SELECT ob_project_level(m.role, m.deactivated_at IS NOT NULL, pm.role, p.visibility,
                                                p.archived_at IS NOT NULL) AS level) l
    WHERE p.workspace_id = ws AND l.level <> 'none'
$$;

-- The people a person can see: everyone for owner, admins and members; for a guest, the owner, the
-- admins, themselves and the people who can see one of the guest's projects. (Channels and DMs
-- join this in M4.)
CREATE FUNCTION ob_visible_people(ws uuid, uid uuid)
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
      )
$$;
