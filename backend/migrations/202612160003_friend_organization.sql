ALTER TABLE users ADD COLUMN friend_status TEXT NOT NULL DEFAULT 'online' CHECK(friend_status IN ('online','away','busy'));
ALTER TABLE users ADD COLUMN friend_message TEXT NOT NULL DEFAULT '';
CREATE TABLE friend_groups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    owner_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    UNIQUE(owner_id,name)
) STRICT;
CREATE TABLE friend_preferences (
    owner_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    friend_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    note TEXT NOT NULL DEFAULT '',
    group_id INTEGER REFERENCES friend_groups(id) ON DELETE SET NULL,
    PRIMARY KEY(owner_id,friend_id)
) STRICT;
