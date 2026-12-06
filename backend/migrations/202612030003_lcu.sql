ALTER TABLE users ADD COLUMN pending_name TEXT;
ALTER TABLE users ADD COLUMN pending_tag TEXT;
ALTER TABLE users ADD COLUMN pending_request TEXT;
ALTER TABLE users ADD COLUMN binding_error TEXT;

-- Pre-LCU bindings were resolved by Account-V1. Keep the name for revalidation.
UPDATE users SET pending_name = riot_id, pending_tag = tag_line,
    pending_request = lower(hex(randomblob(16))), puuid = NULL, riot_id = NULL, tag_line = NULL
WHERE puuid IS NOT NULL;

ALTER TABLE rooms ADD COLUMN room_key TEXT NOT NULL DEFAULT '';
UPDATE rooms SET room_key = lower(hex(randomblob(16)));
CREATE UNIQUE INDEX rooms_by_key ON rooms(room_key);

CREATE TABLE collector_pairings (
    code_hash TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL UNIQUE REFERENCES users(id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
) STRICT;

CREATE TABLE collectors (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    puuid TEXT NOT NULL
) STRICT;

