CREATE TABLE user_game_accounts (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    puuid TEXT NOT NULL,
    riot_id TEXT NOT NULL,
    tag_line TEXT NOT NULL,
    UNIQUE(user_id, puuid)
) STRICT;

INSERT INTO user_game_accounts(user_id,puuid,riot_id,tag_line)
SELECT id,puuid,riot_id,tag_line FROM users
WHERE puuid IS NOT NULL AND riot_id IS NOT NULL AND tag_line IS NOT NULL;

DROP INDEX users_by_puuid;
CREATE INDEX user_game_accounts_puuid ON user_game_accounts(puuid);
ALTER TABLE users ADD COLUMN account_status TEXT;

-- Saved accounts may be shared. Only the active identity must be unique in a room.
CREATE TRIGGER room_identity_on_join BEFORE INSERT ON members
WHEN EXISTS (
    SELECT 1 FROM members m JOIN users existing ON existing.id=m.user_id
    JOIN users incoming ON incoming.id=NEW.user_id
    WHERE m.room_id=NEW.room_id AND existing.puuid=incoming.puuid
)
BEGIN SELECT RAISE(ABORT,'room_game_account_conflict'); END;

CREATE TRIGGER room_identity_on_switch BEFORE UPDATE OF puuid ON users
WHEN NEW.puuid IS NOT NULL AND EXISTS (
    SELECT 1 FROM members own JOIN members other ON other.room_id=own.room_id
    JOIN users u ON u.id=other.user_id
    WHERE own.user_id=NEW.id AND u.id<>NEW.id AND u.puuid=NEW.puuid
)
BEGIN SELECT RAISE(ABORT,'room_game_account_conflict'); END;
