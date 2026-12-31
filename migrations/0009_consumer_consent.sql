-- Explicit consent is versioned. No legacy fixture is represented as real-data consent.
CREATE TABLE consumer_consents (
 owner_hash TEXT PRIMARY KEY,
 collection TEXT NOT NULL CHECK(collection IN ('pending','accepted','withdrawn','legacy_preview')),
 sharing TEXT NOT NULL CHECK(sharing IN ('pending','accepted','withdrawn','legacy_preview')),
 policy_version TEXT NOT NULL
);
CREATE TABLE consumer_consent_events (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 owner_hash TEXT NOT NULL,
 choice TEXT NOT NULL CHECK(choice IN ('collection','sharing')),
 state TEXT NOT NULL CHECK(state IN ('accepted','withdrawn')),
 policy_version TEXT NOT NULL,
 at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TRIGGER consent_event_no_update BEFORE UPDATE ON consumer_consent_events BEGIN SELECT RAISE(ABORT,'immutable consent history'); END;
CREATE TRIGGER consent_event_no_delete BEFORE DELETE ON consumer_consent_events BEGIN SELECT RAISE(ABORT,'immutable consent history'); END;

CREATE TABLE disclosure_events (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 patient_id TEXT NOT NULL REFERENCES patients(id),
 recipient_kind TEXT NOT NULL CHECK(recipient_kind IN ('assistant','caregiver')),
 recipient_ref TEXT NOT NULL,
 operation TEXT NOT NULL,
 at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TRIGGER disclosure_no_update BEFORE UPDATE ON disclosure_events BEGIN SELECT RAISE(ABORT,'immutable disclosure history'); END;
CREATE TRIGGER disclosure_no_delete BEFORE DELETE ON disclosure_events BEGIN SELECT RAISE(ABORT,'immutable disclosure history'); END;
