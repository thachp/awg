-- A server-owned identity link; never create a link based on a matching email.
CREATE TABLE awg_identity_map (
 better_auth_id TEXT PRIMARY KEY NOT NULL REFERENCES user(id),
 actor TEXT NOT NULL UNIQUE CHECK (actor LIKE 'user_%'),
 linked_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
