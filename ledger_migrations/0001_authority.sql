-- Keep this database separate from all clinical databases and never rewind it.
CREATE TABLE authority (
 singleton INTEGER PRIMARY KEY CHECK(singleton=1),
 epoch INTEGER NOT NULL CHECK(epoch>=0),
 pending INTEGER NOT NULL CHECK(pending IN (0,1))
);
INSERT INTO authority VALUES(1,0,0);
CREATE TABLE authority_events (
 epoch INTEGER PRIMARY KEY,
 action TEXT NOT NULL,
 owner_hash TEXT NOT NULL,
 started_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TRIGGER authority_events_no_update BEFORE UPDATE ON authority_events BEGIN SELECT RAISE(ABORT,'immutable authority audit'); END;
CREATE TRIGGER authority_events_no_delete BEFORE DELETE ON authority_events BEGIN SELECT RAISE(ABORT,'immutable authority audit'); END;
CREATE TABLE deletion_requests (
 owner_hash TEXT PRIMARY KEY,
 patient_id TEXT NOT NULL UNIQUE,
 epoch INTEGER NOT NULL REFERENCES authority_events(epoch),
 requested_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TRIGGER deletion_no_update BEFORE UPDATE ON deletion_requests BEGIN SELECT RAISE(ABORT,'immutable deletion request'); END;
CREATE TRIGGER deletion_no_delete BEFORE DELETE ON deletion_requests BEGIN SELECT RAISE(ABORT,'immutable deletion request'); END;
-- A separate event records verified purge, once it has actually occurred.
CREATE TABLE deletion_completion (
 owner_hash TEXT PRIMARY KEY REFERENCES deletion_requests(owner_hash),
 active_purged_at TEXT NOT NULL,
 backup_expiry_not_before TEXT NOT NULL,
 verified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TRIGGER completion_no_update BEFORE UPDATE ON deletion_completion BEGIN SELECT RAISE(ABORT,'immutable deletion completion'); END;
CREATE TRIGGER completion_no_delete BEFORE DELETE ON deletion_completion BEGIN SELECT RAISE(ABORT,'immutable deletion completion'); END;
