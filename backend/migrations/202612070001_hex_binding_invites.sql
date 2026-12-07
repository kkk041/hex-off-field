CREATE TABLE hex_binding_invites (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    round_id INTEGER NOT NULL UNIQUE REFERENCES hex_rounds(id) ON DELETE CASCADE,
    sender_id INTEGER NOT NULL REFERENCES members(user_id) ON DELETE CASCADE,
    target_id INTEGER NOT NULL REFERENCES members(user_id) ON DELETE CASCADE,
    slot INTEGER NOT NULL CHECK (slot BETWEEN 0 AND 2),
    card_id TEXT NOT NULL,
    declined INTEGER NOT NULL DEFAULT 0 CHECK (declined IN (0, 1)),
    CHECK (sender_id <> target_id)
) STRICT;
