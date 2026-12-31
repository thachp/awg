CREATE TABLE personal_deletions (
 owner_hash TEXT PRIMARY KEY,
 epoch INTEGER NOT NULL REFERENCES authority_events(epoch),
 requested_at TEXT NOT NULL DEFAULT(strftime('%Y-%m-%dT%H:%M:%fZ','now')),
 active_purged_at TEXT
);
CREATE TRIGGER personal_deletion_no_delete BEFORE DELETE ON personal_deletions BEGIN SELECT RAISE(ABORT,'immutable personal deletion request'); END;
CREATE TRIGGER personal_deletion_no_rewrite BEFORE UPDATE ON personal_deletions WHEN new.owner_hash!=old.owner_hash OR new.epoch!=old.epoch OR new.requested_at!=old.requested_at OR old.active_purged_at IS NOT NULL BEGIN SELECT RAISE(ABORT,'immutable personal deletion request'); END;
