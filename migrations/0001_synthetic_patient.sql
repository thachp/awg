-- AWG synthetic pilot only. No real patient health data allowed.
PRAGMA foreign_keys = ON;
CREATE TABLE patients (
  id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
  owner_subject TEXT NOT NULL UNIQUE,
  mode TEXT NOT NULL DEFAULT 'synthetic' CHECK(mode='synthetic'),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TABLE patient_grants (
  patient_id TEXT NOT NULL REFERENCES patients(id),
  actor_subject TEXT NOT NULL,
  role TEXT NOT NULL CHECK(role IN ('owner','caregiver')),
  can_read INTEGER NOT NULL CHECK(can_read IN (0,1)),
  can_record INTEGER NOT NULL CHECK(can_record IN (0,1)),
  revoked_at TEXT,
  PRIMARY KEY (patient_id, actor_subject)
);
CREATE TABLE resource_versions (
  patient_id TEXT NOT NULL REFERENCES patients(id),
  resource_id TEXT NOT NULL,
  version INTEGER NOT NULL CHECK(version>0),
  resource_type TEXT NOT NULL CHECK(resource_type IN ('Observation','Condition','MedicationStatement','MedicationAdministration')),
  effective_at TEXT NOT NULL,
  recorded_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  actor_subject TEXT NOT NULL,
  operation TEXT NOT NULL CHECK(operation IN ('create','correct','void')),
  idempotency_key TEXT,
  resource_json TEXT NOT NULL CHECK(json_valid(resource_json)),
  PRIMARY KEY(patient_id,resource_id,version),
  UNIQUE(patient_id,idempotency_key),
  CHECK(COALESCE(json_extract(resource_json,'$.resourceType')=resource_type,0)),
  CHECK(COALESCE(json_extract(resource_json,'$.id')=resource_id,0)),
  CHECK(COALESCE(json_extract(resource_json,'$.subject.reference')='Patient/'||patient_id,0)) 
);
CREATE INDEX resource_timeline ON resource_versions(patient_id,effective_at,resource_type);
CREATE TABLE audit_events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  actor_subject TEXT,
  patient_id TEXT REFERENCES patients(id),
  source TEXT NOT NULL CHECK(source IN ('web','mcp','service')),
  operation TEXT NOT NULL CHECK(operation IN ('profile.create','profile.read','resource.read','resource.create','audit.read','access.denied')),
  outcome TEXT NOT NULL CHECK(outcome IN ('success','denied','duplicate','failure')),
  resource_id TEXT
);
CREATE INDEX audit_patient ON audit_events(patient_id,at);
CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_events BEGIN SELECT RAISE(ABORT,'audit events are append-only'); END;
CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit_events BEGIN SELECT RAISE(ABORT,'audit events are append-only'); END;
CREATE TRIGGER resource_no_update BEFORE UPDATE ON resource_versions BEGIN SELECT RAISE(ABORT,'resource versions are immutable'); END;
CREATE TRIGGER resource_no_delete BEFORE DELETE ON resource_versions BEGIN SELECT RAISE(ABORT,'resource versions are immutable'); END;
