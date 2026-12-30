-- Preserve every resource revision. Record controls are a separate append-only audit stream.
CREATE TABLE record_control_events (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 patient_id TEXT NOT NULL REFERENCES patients(id),
 actor_subject TEXT NOT NULL,
 resource_id TEXT,
 operation TEXT NOT NULL CHECK(operation IN ('correct','void','export','history.read')),
 source TEXT NOT NULL CHECK(source IN ('web','mcp')),
 outcome TEXT NOT NULL CHECK(outcome IN ('success','duplicate','denied','conflict')),
 at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TRIGGER record_control_audit_no_update BEFORE UPDATE ON record_control_events BEGIN SELECT RAISE(ABORT,'record control audit is append-only'); END;
CREATE TRIGGER record_control_audit_no_delete BEFORE DELETE ON record_control_events BEGIN SELECT RAISE(ABORT,'record control audit is append-only'); END;
CREATE TABLE caregiver_invites (
 invite_id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
 patient_id TEXT NOT NULL REFERENCES patients(id),
 owner_subject TEXT NOT NULL,
 recipient_subject TEXT NOT NULL,
 token_hash TEXT NOT NULL UNIQUE,
 status TEXT NOT NULL CHECK(status IN ('pending','accepted','revoked')),
 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
 expires_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now','+1 day')),
 accepted_at TEXT
);
CREATE TABLE caregiver_events (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 patient_id TEXT NOT NULL REFERENCES patients(id),
 actor_subject TEXT NOT NULL,
 recipient_subject TEXT NOT NULL,
 operation TEXT NOT NULL CHECK(operation IN ('invite','accept','revoke','cancel')),
 outcome TEXT NOT NULL CHECK(outcome IN ('success','denied')),
 at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TRIGGER caregiver_audit_no_update BEFORE UPDATE ON caregiver_events BEGIN SELECT RAISE(ABORT,'caregiver audit is append-only'); END;
CREATE TRIGGER caregiver_audit_no_delete BEFORE DELETE ON caregiver_events BEGIN SELECT RAISE(ABORT,'caregiver audit is append-only'); END;
