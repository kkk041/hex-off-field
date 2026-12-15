ALTER TABLE users ADD COLUMN friend_id INTEGER;

WITH preferred AS (
    SELECT COALESCE(
        (SELECT id FROM users WHERE username='admin' ORDER BY id LIMIT 1),
        (SELECT id FROM users ORDER BY COALESCE(created_at,id),id LIMIT 1)
    ) AS id
)
UPDATE users SET friend_id=0 WHERE id=(SELECT id FROM preferred);

WITH ranked AS (
    SELECT id, ROW_NUMBER() OVER (ORDER BY COALESCE(created_at,id),id) AS friend_id
    FROM users WHERE friend_id IS NULL
)
UPDATE users
SET friend_id=(SELECT ranked.friend_id FROM ranked WHERE ranked.id=users.id)
WHERE friend_id IS NULL;

CREATE UNIQUE INDEX users_friend_id ON users(friend_id) WHERE friend_id IS NOT NULL;

CREATE TABLE friendships (
    user_low INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    user_high INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    requested_by INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    accepted_at INTEGER,
    PRIMARY KEY (user_low,user_high),
    CHECK (user_low < user_high),
    CHECK (requested_by=user_low OR requested_by=user_high)
) STRICT;

CREATE INDEX friendships_requested_by ON friendships(requested_by,accepted_at);
