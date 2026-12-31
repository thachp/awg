-- Isolated, explicitly opted-in personal journal. No synthetic resources are copied.
CREATE TABLE personal_journals (
 owner_hash TEXT PRIMARY KEY,
 journal_id TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(16)))),
 collection INTEGER NOT NULL DEFAULT 0 CHECK(collection IN (0,1)),
 deleting INTEGER NOT NULL DEFAULT 0 CHECK(deleting IN (0,1)),
 policy_version TEXT NOT NULL,
 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TABLE personal_assistant_grants (
 owner_hash TEXT NOT NULL REFERENCES personal_journals(owner_hash),
 client_id TEXT NOT NULL,
 can_read INTEGER NOT NULL CHECK(can_read IN (0,1)),
 can_write INTEGER NOT NULL CHECK(can_write IN (0,1)),
 PRIMARY KEY(owner_hash,client_id)
);
CREATE TABLE personal_records (
 owner_hash TEXT NOT NULL REFERENCES personal_journals(owner_hash),
 resource_id TEXT NOT NULL,
 idempotency_key TEXT NOT NULL,
 request_hash TEXT NOT NULL,
 effective_at TEXT NOT NULL,
 kind TEXT NOT NULL,
 resource_json TEXT NOT NULL CHECK(json_valid(resource_json)),
 voided_at TEXT,
 recorded_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
 PRIMARY KEY(owner_hash,resource_id), UNIQUE(owner_hash,idempotency_key),
 CHECK(json_extract(resource_json,'$.id')=resource_id)
);
CREATE INDEX personal_timeline ON personal_records(owner_hash,effective_at);
CREATE TABLE personal_audit (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 owner_hash TEXT NOT NULL REFERENCES personal_journals(owner_hash),
 at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
 source TEXT NOT NULL CHECK(source IN ('web','mcp')),
 operation TEXT NOT NULL,
 recipient_ref TEXT,
 record_id TEXT
);
CREATE INDEX personal_audit_owner ON personal_audit(owner_hash,id);

CREATE TRIGGER personal_record_immutable BEFORE UPDATE ON personal_records WHEN new.owner_hash!=old.owner_hash OR new.resource_id!=old.resource_id OR new.resource_json!=old.resource_json OR new.request_hash!=old.request_hash OR new.kind!=old.kind OR new.effective_at!=old.effective_at OR new.idempotency_key!=old.idempotency_key OR new.recorded_at!=old.recorded_at OR old.voided_at IS NOT NULL OR new.voided_at IS NULL BEGIN SELECT RAISE(ABORT,'personal record immutable except void'); END;
CREATE TRIGGER personal_record_no_delete BEFORE DELETE ON personal_records WHEN NOT EXISTS(SELECT 1 FROM personal_journals WHERE owner_hash=old.owner_hash AND deleting=1) BEGIN SELECT RAISE(ABORT,'personal record purge requires deletion'); END;
CREATE TRIGGER personal_audit_no_update BEFORE UPDATE ON personal_audit BEGIN SELECT RAISE(ABORT,'immutable personal audit'); END;
CREATE TRIGGER personal_audit_no_delete BEFORE DELETE ON personal_audit WHEN NOT EXISTS(SELECT 1 FROM personal_journals WHERE owner_hash=old.owner_hash AND deleting=1) BEGIN SELECT RAISE(ABORT,'personal audit purge requires deletion'); END;
