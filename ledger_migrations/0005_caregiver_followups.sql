-- A deletion recipient follow-up for a caregiver who received real records.
-- Only opaque account/grant identifiers; no journal content or contact address.
CREATE TABLE personal_caregiver_followups (
 owner_hash TEXT NOT NULL,
 recipient_hash TEXT NOT NULL,
 due_at TEXT NOT NULL,
 completed_at TEXT,
 PRIMARY KEY(owner_hash,recipient_hash)
);
CREATE TRIGGER personal_caregiver_followups_immutable BEFORE UPDATE ON personal_caregiver_followups
WHEN NEW.owner_hash<>OLD.owner_hash OR NEW.recipient_hash<>OLD.recipient_hash OR NEW.due_at<>OLD.due_at OR OLD.completed_at IS NOT NULL OR NEW.completed_at IS NULL
BEGIN SELECT RAISE(ABORT,'caregiver followup immutable except completion'); END;
CREATE TRIGGER personal_caregiver_followups_no_delete BEFORE DELETE ON personal_caregiver_followups BEGIN SELECT RAISE(ABORT,'caregiver followup must remain'); END;
