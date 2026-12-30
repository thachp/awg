ALTER TABLE import_batches ADD COLUMN variant TEXT NOT NULL DEFAULT 'basic' CHECK(variant IN ('basic','messy'));
CREATE TABLE tracker_preferences (
 patient_id TEXT NOT NULL REFERENCES patients(id),
 tracker TEXT NOT NULL CHECK(tracker IN ('pain','bp','weight','height','heart_rate','temperature','oxygen_saturation','blood_glucose','symptoms','medications','conditions','daily')),
 visible INTEGER NOT NULL CHECK(visible IN (0,1)),
 PRIMARY KEY(patient_id,tracker)
);
CREATE TABLE tracker_preference_events (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 patient_id TEXT NOT NULL REFERENCES patients(id),
 actor_subject TEXT NOT NULL,
 tracker TEXT NOT NULL,
 visible INTEGER NOT NULL CHECK(visible IN (0,1)),
 at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TRIGGER tracker_preferences_audit_no_update BEFORE UPDATE ON tracker_preference_events BEGIN SELECT RAISE(ABORT,'tracker history is append-only'); END;
CREATE TRIGGER tracker_preferences_audit_no_delete BEFORE DELETE ON tracker_preference_events BEGIN SELECT RAISE(ABORT,'tracker history is append-only'); END;
