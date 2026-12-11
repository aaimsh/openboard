-- The people a person can see, as 0009 said, worked out quicker: a guest's projects are read once,
-- not again for each person in the workspace, so whom each guest sees (taken before and after
-- every change of access) no longer grows with guests, people and projects together.
--
-- Everyone for owner, admins and members; for a guest, the owner, the admins, themselves, the
-- people who can see one of the guest's projects, and the people in the guest's private channels
-- and direct messages. Nobody, for someone deactivated or not in the workspace.
CREATE OR REPLACE FUNCTION ob_visible_people(ws uuid, uid uuid)
RETURNS SETOF uuid LANGUAGE sql STABLE AS $$
    SELECT other.user_id
    FROM workspace_member me
    JOIN workspace_member other ON other.workspace_id = me.workspace_id
    WHERE me.workspace_id = ws AND me.user_id = uid AND me.deactivated_at IS NULL
      AND (me.role <> 'guest' OR other.role IN ('owner', 'admin') OR other.user_id = uid)
    UNION
    -- (ob_visible_projects has none for someone deactivated.)
    SELECT other.user_id
    FROM workspace_member me
    CROSS JOIN LATERAL ob_visible_projects(ws, uid) vp
    JOIN project p ON p.id = vp.project_id
    JOIN workspace_member other ON other.workspace_id = me.workspace_id
    LEFT JOIN project_member opm ON opm.project_id = p.id AND opm.user_id = other.user_id
    WHERE me.workspace_id = ws AND me.user_id = uid AND me.role = 'guest'
      AND ob_project_level(other.role, false, opm.role, p.visibility, false) <> 'none'
    UNION
    -- (A channel's people are in its workspace: channel_member's foreign keys.)
    SELECT theirs.user_id
    FROM workspace_member me
    JOIN channel_member mine ON mine.workspace_id = me.workspace_id AND mine.user_id = uid
    JOIN channel_member theirs ON theirs.channel_id = mine.channel_id
    WHERE me.workspace_id = ws AND me.user_id = uid AND me.deactivated_at IS NULL AND me.role = 'guest'
$$;
