-- An edit or deletion rewrites the earlier events of its message, so the old text doesn't stay in
-- the log clients catch up from (service/chat.rs). They are found by the message's id.
CREATE INDEX event_message ON event (workspace_id, scope_id, (data->>'id')) WHERE scope = 'channel';
