CREATE TABLE room_farewell_games (
    room_id INTEGER NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    game_id TEXT NOT NULL,
    PRIMARY KEY (room_id, game_id)
);
