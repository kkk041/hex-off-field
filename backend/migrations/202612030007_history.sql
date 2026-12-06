ALTER TABLE collector_pairings ADD COLUMN history_scope INTEGER NOT NULL DEFAULT 0 CHECK (history_scope IN (0, 1));

CREATE TABLE official_history (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    puuid TEXT NOT NULL,
    platform_id TEXT NOT NULL,
    game_id TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    details TEXT NOT NULL CHECK (json_valid(details)),
    PRIMARY KEY (user_id, puuid, platform_id, game_id)
) STRICT;

CREATE INDEX official_history_recent ON official_history(user_id, puuid, started_at DESC);

