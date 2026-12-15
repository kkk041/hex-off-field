CREATE TABLE room_spectators (
    user_id INTEGER PRIMARY KEY REFERENCES users(id),
    room_id INTEGER NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    joined_at INTEGER NOT NULL
) STRICT;

CREATE INDEX room_spectators_by_room ON room_spectators(room_id, joined_at, user_id);

ALTER TABLE members ADD COLUMN promoted_at INTEGER;
