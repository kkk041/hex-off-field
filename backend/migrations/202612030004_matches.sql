CREATE TABLE match (
    platform_id TEXT NOT NULL,
    game_id TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    duration_seconds INTEGER NOT NULL CHECK (duration_seconds > 0),
    game_mode TEXT NOT NULL,
    map_id INTEGER NOT NULL CHECK (map_id > 0),
    queue_id INTEGER,
    winning_team_id INTEGER CHECK (winning_team_id IN (100, 200)),
    PRIMARY KEY (platform_id, game_id)
) STRICT;

CREATE TABLE match_player (
    platform_id TEXT NOT NULL,
    game_id TEXT NOT NULL,
    puuid TEXT NOT NULL,
    participant_id INTEGER NOT NULL CHECK (participant_id BETWEEN 1 AND 10),
    game_name TEXT NOT NULL,
    champion_id INTEGER NOT NULL CHECK (champion_id > 0),
    team_id INTEGER NOT NULL CHECK (team_id IN (100, 200)),
    champion_damage INTEGER NOT NULL CHECK (champion_damage >= 0),
    stats_json TEXT NOT NULL CHECK (json_valid(stats_json)),
    PRIMARY KEY (platform_id, game_id, puuid),
    UNIQUE (platform_id, game_id, participant_id),
    FOREIGN KEY (platform_id, game_id) REFERENCES match(platform_id, game_id)
) STRICT;

-- Room codes and numeric row IDs can be reused after the last member leaves.
CREATE TABLE room_match (
    room_key TEXT NOT NULL,
    room_code TEXT NOT NULL,
    platform_id TEXT NOT NULL,
    game_id TEXT NOT NULL,
    owner_player_team_id INTEGER NOT NULL CHECK (owner_player_team_id IN (100, 200)),
    member_snapshot TEXT NOT NULL CHECK (json_valid(member_snapshot)),
    PRIMARY KEY (room_key, platform_id, game_id),
    FOREIGN KEY (platform_id, game_id) REFERENCES match(platform_id, game_id)
) STRICT;

