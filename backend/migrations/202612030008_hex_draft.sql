CREATE TABLE hex_rounds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    room_id INTEGER NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    deadline_at INTEGER NOT NULL
) STRICT;

CREATE INDEX hex_rounds_by_room ON hex_rounds(room_id, id DESC);

CREATE TABLE hex_hands (
    round_id INTEGER NOT NULL REFERENCES hex_rounds(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id),
    cards TEXT NOT NULL CHECK (json_valid(cards) AND json_array_length(cards) = 6),
    refreshed INTEGER NOT NULL DEFAULT 0 CHECK (refreshed BETWEEN 0 AND 7),
    selected_slot INTEGER CHECK (selected_slot BETWEEN 0 AND 2),
    automatic INTEGER NOT NULL DEFAULT 0 CHECK (automatic IN (0, 1)),
    PRIMARY KEY (round_id, user_id)
) STRICT;

CREATE INDEX hex_hands_pending ON hex_hands(round_id) WHERE selected_slot IS NULL;
