-- Additive recipient follow-up ledger; keep existing immutable ChatGPT and
-- Cloudflare rows and triggers untouched. No health content or raw identifiers.
CREATE TABLE IF NOT EXISTS personal_additional_recipient_followups (
 owner_hash TEXT NOT NULL REFERENCES personal_deletions(owner_hash),
 recipient TEXT NOT NULL CHECK(recipient IN ('anthropic')),
 due_at TEXT NOT NULL,
 completed_at TEXT,
 PRIMARY KEY(owner_hash,recipient)
);
CREATE TRIGGER IF NOT EXISTS personal_additional_followup_no_delete BEFORE DELETE ON personal_additional_recipient_followups BEGIN SELECT RAISE(ABORT,'immutable deletion followup'); END;
CREATE TRIGGER IF NOT EXISTS personal_additional_followup_no_rewrite BEFORE UPDATE ON personal_additional_recipient_followups WHEN new.owner_hash!=old.owner_hash OR new.recipient!=old.recipient OR new.due_at!=old.due_at OR old.completed_at IS NOT NULL BEGIN SELECT RAISE(ABORT,'immutable deletion followup'); END;
