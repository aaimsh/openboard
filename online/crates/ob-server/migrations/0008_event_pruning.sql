-- Events up to and including this seq have been pruned. A client whose cursor is older must reload
-- the snapshot (`resync`).
ALTER TABLE workspace ADD COLUMN events_pruned_seq bigint NOT NULL DEFAULT 0 CHECK (events_pruned_seq >= 0);
