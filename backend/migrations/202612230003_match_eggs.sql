CREATE TABLE room_match_eggs (
    room_key TEXT NOT NULL,
    platform_id TEXT NOT NULL,
    game_id TEXT NOT NULL,
    user_id INTEGER NOT NULL,
    throws INTEGER NOT NULL CHECK (throws > 0),
    last_at INTEGER NOT NULL,
    PRIMARY KEY (room_key, platform_id, game_id, user_id),
    FOREIGN KEY (room_key, platform_id, game_id)
        REFERENCES room_match(room_key, platform_id, game_id) ON DELETE CASCADE
) STRICT;
