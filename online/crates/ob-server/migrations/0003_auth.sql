-- Sessions, API tokens, reset links, invites and the audit log. Only SHA-256 hashes of secrets.
CREATE TABLE auth_token (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES app_user (id),
    workspace_id uuid REFERENCES workspace (id) ON DELETE CASCADE,
    kind text NOT NULL CHECK (kind IN ('session', 'api')),
    token_hash bytea NOT NULL UNIQUE CHECK (length(token_hash) = 32),
    label text NOT NULL DEFAULT '',
    scope text NOT NULL DEFAULT 'write' CHECK (scope IN ('read', 'write')),
    created_at timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz,
    expires_at timestamptz,
    revoked_at timestamptz,
    CHECK (kind = 'session' OR workspace_id IS NOT NULL)
);
CREATE INDEX auth_token_user ON auth_token (user_id) WHERE revoked_at IS NULL;

CREATE TABLE password_reset (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES app_user (id),
    token_hash bytea NOT NULL UNIQUE CHECK (length(token_hash) = 32),
    created_by uuid REFERENCES app_user (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    used_at timestamptz
);

CREATE TABLE invite (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspace (id) ON DELETE CASCADE,
    token_hash bytea NOT NULL UNIQUE CHECK (length(token_hash) = 32),
    role text NOT NULL CHECK (role IN ('admin', 'member', 'guest')),
    created_by uuid NOT NULL REFERENCES app_user (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    max_uses integer NOT NULL DEFAULT 1 CHECK (max_uses > 0),
    uses integer NOT NULL DEFAULT 0 CHECK (uses >= 0 AND uses <= max_uses),
    revoked_at timestamptz,
    UNIQUE (workspace_id, id)
);

-- Failed sign-ins, for the per-email limit (5 in 15 minutes).
CREATE TABLE login_failure (
    email_norm text NOT NULL,
    at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX login_failure_email ON login_failure (email_norm, at);

CREATE TABLE audit_log (
    id bigserial PRIMARY KEY,
    workspace_id uuid REFERENCES workspace (id),
    actor_id uuid REFERENCES app_user (id),
    at timestamptz NOT NULL DEFAULT now(),
    action text NOT NULL,
    target text NOT NULL DEFAULT '',
    data jsonb NOT NULL DEFAULT '{}'
);
CREATE INDEX audit_log_workspace ON audit_log (workspace_id, id);

CREATE FUNCTION ob_audit_is_append_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'audit rows cannot be changed or deleted' USING ERRCODE = 'restrict_violation';
END
$$;

CREATE TRIGGER audit_log_no_update_or_delete BEFORE UPDATE OR DELETE ON audit_log
    FOR EACH ROW EXECUTE FUNCTION ob_audit_is_append_only();
CREATE TRIGGER audit_log_no_truncate BEFORE TRUNCATE ON audit_log
    FOR EACH STATEMENT EXECUTE FUNCTION ob_audit_is_append_only();
