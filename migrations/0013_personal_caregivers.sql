-- Independent opt-in grants for real adult self-journals. One grant per invitation;
-- no owner/recipient reassignment or revival of consumed links.
CREATE TABLE personal_caregiver_access (
 share_id TEXT PRIMARY KEY,
 owner_hash TEXT NOT NULL REFERENCES personal_journals(owner_hash),
 recipient_hash TEXT,
 code_hash TEXT UNIQUE,
 email_binding TEXT,
 encrypted_meta TEXT NOT NULL CHECK(json_valid(encrypted_meta)),
 status TEXT NOT NULL DEFAULT 'pending' CHECK(status IN ('pending','accepted','revoked')),
 policy_version TEXT NOT NULL,
 include_history INTEGER NOT NULL DEFAULT 0 CHECK(include_history IN (0,1)),
 can_read INTEGER NOT NULL CHECK(can_read IN (0,1)),
 can_write INTEGER NOT NULL CHECK(can_write IN (0,1)),
 owner_chatgpt INTEGER NOT NULL CHECK(owner_chatgpt IN (0,1)),
 owner_claude INTEGER NOT NULL CHECK(owner_claude IN (0,1)),
 recipient_chatgpt INTEGER NOT NULL DEFAULT 0 CHECK(recipient_chatgpt IN (0,1)),
 recipient_claude INTEGER NOT NULL DEFAULT 0 CHECK(recipient_claude IN (0,1)),
 expires_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now','+24 hours')),
 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
 accepted_at TEXT,
 revoked_at TEXT,
 CHECK(can_read=1 OR can_write=1),
 CHECK(recipient_hash IS NULL OR recipient_hash<>owner_hash),
 CHECK((status='pending' AND recipient_hash IS NULL AND code_hash IS NOT NULL AND email_binding IS NOT NULL) OR (status='accepted' AND recipient_hash IS NOT NULL AND code_hash IS NULL AND email_binding IS NULL) OR status='revoked'),
 CHECK(recipient_chatgpt<=owner_chatgpt AND recipient_claude<=owner_claude)
);
CREATE INDEX personal_caregiver_owner ON personal_caregiver_access(owner_hash,status);
CREATE INDEX personal_caregiver_recipient ON personal_caregiver_access(recipient_hash,status);
CREATE UNIQUE INDEX personal_caregiver_accepted_unique ON personal_caregiver_access(owner_hash,recipient_hash) WHERE status='accepted';
CREATE TRIGGER personal_caregiver_identity_immutable BEFORE UPDATE ON personal_caregiver_access
WHEN NEW.share_id<>OLD.share_id OR NEW.owner_hash<>OLD.owner_hash OR NEW.encrypted_meta<>OLD.encrypted_meta OR NEW.policy_version<>OLD.policy_version OR NEW.include_history<>OLD.include_history OR NEW.can_read<>OLD.can_read OR NEW.can_write<>OLD.can_write OR NEW.owner_chatgpt<>OLD.owner_chatgpt OR NEW.owner_claude<>OLD.owner_claude OR NEW.expires_at<>OLD.expires_at OR NEW.created_at<>OLD.created_at OR (OLD.recipient_hash IS NOT NULL AND NEW.recipient_hash IS NOT OLD.recipient_hash) OR (OLD.status='revoked' AND NEW.status<>'revoked') OR (OLD.status='accepted' AND NEW.status='pending')
BEGIN SELECT RAISE(ABORT,'caregiver grant cannot be reassigned or revived'); END;
ALTER TABLE personal_audit ADD COLUMN caregiver_ref TEXT;
