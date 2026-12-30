CREATE TABLE import_batches (
 patient_id TEXT NOT NULL REFERENCES patients(id),
 actor_subject TEXT NOT NULL,
 requester_client_id TEXT NOT NULL,
 batch_id TEXT NOT NULL,
 fixture TEXT NOT NULL CHECK(fixture='sample-history-v1'),
 status TEXT NOT NULL CHECK(status IN ('pending','approved','committed','rejected')),
 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
 reviewed_at TEXT,
 committed_at TEXT,
 inserted_count INTEGER NOT NULL DEFAULT 0,
 PRIMARY KEY(patient_id,batch_id)
);
CREATE TABLE import_events (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
 patient_id TEXT NOT NULL REFERENCES patients(id),
 actor_subject TEXT NOT NULL,
 batch_id TEXT NOT NULL,
 source TEXT NOT NULL CHECK(source IN ('web','mcp')),
 operation TEXT NOT NULL CHECK(operation IN ('preview','approve','reject','commit')),
 outcome TEXT NOT NULL CHECK(outcome IN ('success','duplicate','denied'))
);
CREATE TRIGGER import_audit_no_update BEFORE UPDATE ON import_events BEGIN SELECT RAISE(ABORT,'import events are append-only'); END;
CREATE TRIGGER import_audit_no_delete BEFORE DELETE ON import_events BEGIN SELECT RAISE(ABORT,'import events are append-only'); END;
