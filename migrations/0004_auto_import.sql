ALTER TABLE import_batches ADD COLUMN approval_mode TEXT NOT NULL DEFAULT 'manual' CHECK(approval_mode IN ('manual','auto'));
CREATE TABLE patient_import_settings (
 patient_id TEXT PRIMARY KEY REFERENCES patients(id),
 auto_import INTEGER NOT NULL CHECK(auto_import IN (0,1)),
 updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TABLE import_setting_events (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 patient_id TEXT NOT NULL REFERENCES patients(id),
 actor_subject TEXT NOT NULL,
 at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
 auto_import INTEGER NOT NULL CHECK(auto_import IN (0,1))
);
CREATE TRIGGER import_settings_audit_no_update BEFORE UPDATE ON import_setting_events BEGIN SELECT RAISE(ABORT,'import settings history is append-only'); END;
CREATE TRIGGER import_settings_audit_no_delete BEFORE DELETE ON import_setting_events BEGIN SELECT RAISE(ABORT,'import settings history is append-only'); END;
