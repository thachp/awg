CREATE TABLE agent_grants (
  patient_id TEXT NOT NULL REFERENCES patients(id),
  actor_subject TEXT NOT NULL,
  client_id TEXT NOT NULL,
  can_read INTEGER NOT NULL DEFAULT 0 CHECK(can_read IN (0,1)),
  can_record INTEGER NOT NULL DEFAULT 0 CHECK(can_record IN (0,1)),
  requested_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  approved_at TEXT,
  revoked_at TEXT,
  PRIMARY KEY(patient_id,actor_subject,client_id)
);
CREATE TABLE agent_access_events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  actor_subject TEXT NOT NULL,
  patient_id TEXT REFERENCES patients(id),
  client_id TEXT NOT NULL,
  operation TEXT NOT NULL CHECK(operation IN ('requested','approved','revoked')),
  outcome TEXT NOT NULL CHECK(outcome IN ('success','denied'))
);
CREATE TRIGGER agent_audit_no_update BEFORE UPDATE ON agent_access_events BEGIN SELECT RAISE(ABORT,'agent events are append-only'); END;
CREATE TRIGGER agent_audit_no_delete BEFORE DELETE ON agent_access_events BEGIN SELECT RAISE(ABORT,'agent events are append-only'); END;
