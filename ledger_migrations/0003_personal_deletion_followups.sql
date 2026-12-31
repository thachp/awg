-- Minimal operational ledger: no medical values, prompts, emails or record content.
CREATE TABLE personal_deletion_followups (
 owner_hash TEXT NOT NULL REFERENCES personal_deletions(owner_hash),
 recipient TEXT NOT NULL CHECK(recipient IN ('cloudflare-backup','chatgpt')),
 due_at TEXT NOT NULL,
 completed_at TEXT,
 PRIMARY KEY(owner_hash,recipient)
);
CREATE TRIGGER personal_followup_no_delete BEFORE DELETE ON personal_deletion_followups BEGIN SELECT RAISE(ABORT,'immutable deletion followup'); END;
CREATE TRIGGER personal_followup_no_rewrite BEFORE UPDATE ON personal_deletion_followups WHEN new.owner_hash!=old.owner_hash OR new.recipient!=old.recipient OR new.due_at!=old.due_at OR old.completed_at IS NOT NULL BEGIN SELECT RAISE(ABORT,'immutable deletion followup'); END;
