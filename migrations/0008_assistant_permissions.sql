ALTER TABLE agent_grants ADD COLUMN can_export INTEGER NOT NULL DEFAULT 0 CHECK(can_export IN (0,1));
ALTER TABLE agent_grants ADD COLUMN can_revise INTEGER NOT NULL DEFAULT 0 CHECK(can_revise IN (0,1));
ALTER TABLE agent_grants ADD COLUMN can_import INTEGER NOT NULL DEFAULT 0 CHECK(can_import IN (0,1));
-- Preserve already-approved fictional pilot capabilities; new grants start with advanced scopes off.
UPDATE agent_grants SET can_export=can_read,can_revise=can_record,can_import=can_record WHERE approved_at IS NOT NULL AND revoked_at IS NULL;
CREATE TABLE agent_scope_events(
 id INTEGER PRIMARY KEY AUTOINCREMENT, patient_id TEXT NOT NULL REFERENCES patients(id),actor_subject TEXT NOT NULL,client_id TEXT NOT NULL,
 permission TEXT NOT NULL CHECK(permission IN ('can_read','can_record','can_export','can_revise','can_import')),
 allowed INTEGER NOT NULL CHECK(allowed IN (0,1)),
 at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TRIGGER agent_scope_no_update BEFORE UPDATE ON agent_scope_events BEGIN SELECT RAISE(ABORT,'immutable permission audit'); END;
CREATE TRIGGER agent_scope_no_delete BEFORE DELETE ON agent_scope_events BEGIN SELECT RAISE(ABORT,'immutable permission audit'); END;
