CREATE TABLE room_match_reactions (
    room_key TEXT NOT NULL,
    platform_id TEXT NOT NULL,
    game_id TEXT NOT NULL,
    user_id INTEGER NOT NULL,
    participant_id INTEGER NOT NULL CHECK (participant_id >= 0),
    kind TEXT NOT NULL CHECK (kind IN ('rose','egg','seal','pardon','pan','fireworks')),
    amount INTEGER NOT NULL CHECK (amount > 0),
    last_at INTEGER NOT NULL,
    PRIMARY KEY (room_key, platform_id, game_id, user_id, participant_id, kind),
    FOREIGN KEY (room_key, platform_id, game_id)
        REFERENCES room_match(room_key, platform_id, game_id) ON DELETE CASCADE
) STRICT;

-- The original egg was addressed to the entire lowest group, never to a specific player.
INSERT INTO room_match_reactions
    SELECT room_key, platform_id, game_id, user_id, 0, 'egg', throws, last_at FROM room_match_eggs;
DROP TABLE room_match_eggs;
