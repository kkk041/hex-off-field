CREATE TABLE collector_connections (
    token_hash TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    puuid TEXT NOT NULL,
    heartbeat_at INTEGER,
    lcu_status TEXT CHECK (lcu_status IN ('ready','waitingForLol','accountMismatch')),
    gameflow TEXT CHECK (gameflow IS NULL OR json_valid(gameflow)),
    desktop INTEGER NOT NULL DEFAULT 0,
    active_room_key TEXT,
    coordinated INTEGER NOT NULL DEFAULT 0 CHECK (coordinated IN (0,1))
) STRICT;
INSERT INTO collector_connections(token_hash,user_id,puuid,heartbeat_at,lcu_status,gameflow,desktop,active_room_key)
SELECT token_hash,user_id,puuid,heartbeat_at,lcu_status,gameflow,desktop,active_room_key FROM collectors;
DROP TABLE collectors;
ALTER TABLE collector_connections RENAME TO collectors;
CREATE INDEX collectors_by_user ON collectors(user_id);

CREATE TABLE pairing_requests (
    code_hash TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL,
    room_key TEXT,
    history_scope INTEGER NOT NULL DEFAULT 0 CHECK (history_scope IN (0,1)),
    desktop INTEGER NOT NULL DEFAULT 0
) STRICT;
INSERT INTO pairing_requests SELECT code_hash,user_id,expires_at,room_key,history_scope,desktop FROM collector_pairings;
DROP TABLE collector_pairings;
ALTER TABLE pairing_requests RENAME TO collector_pairings;
CREATE INDEX collector_pairings_by_user ON collector_pairings(user_id);

CREATE TABLE room_collector_leases (
    room_id INTEGER PRIMARY KEY REFERENCES rooms(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL REFERENCES collectors(token_hash) ON DELETE CASCADE
) STRICT;
CREATE INDEX room_collector_leases_by_token ON room_collector_leases(token_hash);
