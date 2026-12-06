ALTER TABLE users ADD COLUMN is_admin INTEGER NOT NULL DEFAULT 0 CHECK (is_admin IN (0,1));
ALTER TABLE users ADD COLUMN disabled INTEGER NOT NULL DEFAULT 0 CHECK (disabled IN (0,1));
ALTER TABLE users ADD COLUMN created_at INTEGER;
ALTER TABLE users ADD COLUMN last_login_at INTEGER;

CREATE TABLE hex_catalog (
    id TEXT PRIMARY KEY,
    family TEXT NOT NULL,
    version INTEGER NOT NULL,
    body TEXT NOT NULL CHECK(json_valid(body)),
    enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
    current INTEGER NOT NULL CHECK(current IN (0,1)),
    created_at INTEGER NOT NULL,
    UNIQUE(family, version)
) STRICT;
CREATE UNIQUE INDEX hex_current_family ON hex_catalog(family) WHERE current = 1;
CREATE TABLE admin_audit (
    id INTEGER PRIMARY KEY,
    actor_id INTEGER NOT NULL REFERENCES users(id),
    action TEXT NOT NULL,
    subject TEXT NOT NULL,
    details TEXT NOT NULL CHECK(json_valid(details)),
    created_at INTEGER NOT NULL
) STRICT;
