-- Preferences are account settings, not journal observations. No existing records are rewritten.
CREATE TABLE IF NOT EXISTS account_display_preferences (
 owner_hash TEXT PRIMARY KEY NOT NULL,
 unit_system TEXT NOT NULL CHECK(unit_system IN ('metric','imperial')),
 timezone TEXT NOT NULL CHECK(length(timezone) BETWEEN 1 AND 80)
);
