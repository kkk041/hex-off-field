CREATE TABLE saved_game_accounts (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    puuid TEXT,
    riot_id TEXT NOT NULL,
    tag_line TEXT NOT NULL,
    request_id TEXT,
    lookup_error TEXT,
    UNIQUE(user_id, puuid)
) STRICT;

INSERT INTO saved_game_accounts(id,user_id,puuid,riot_id,tag_line)
SELECT id,user_id,puuid,riot_id,tag_line FROM user_game_accounts;

INSERT INTO saved_game_accounts(user_id,riot_id,tag_line,request_id,lookup_error)
SELECT u.id,u.pending_name,u.pending_tag,u.pending_request,u.binding_error FROM users u
WHERE u.pending_name IS NOT NULL AND u.pending_tag IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM saved_game_accounts a WHERE a.user_id=u.id
    AND lower(a.riot_id)=lower(u.pending_name) AND lower(a.tag_line)=lower(u.pending_tag)
);

DROP TABLE user_game_accounts;
ALTER TABLE saved_game_accounts RENAME TO user_game_accounts;
CREATE INDEX user_game_accounts_puuid ON user_game_accounts(puuid);

UPDATE users SET riot_id=pending_name,tag_line=pending_tag
WHERE puuid IS NULL AND riot_id IS NULL AND pending_name IS NOT NULL;

-- Preserve the existing one-game-account-per-room guarantee before PUUID lookup.
DROP TRIGGER room_identity_on_join;
DROP TRIGGER room_identity_on_switch;
CREATE TRIGGER room_identity_on_join BEFORE INSERT ON members
WHEN EXISTS (
    SELECT 1 FROM members m JOIN users existing ON existing.id=m.user_id
    JOIN users incoming ON incoming.id=NEW.user_id
    WHERE m.room_id=NEW.room_id AND (existing.puuid=incoming.puuid OR
        (lower(existing.riot_id)=lower(incoming.riot_id) AND lower(existing.tag_line)=lower(incoming.tag_line)))
)
BEGIN SELECT RAISE(ABORT,'room_game_account_conflict'); END;

CREATE TRIGGER room_identity_on_switch BEFORE UPDATE OF puuid,riot_id,tag_line ON users
WHEN EXISTS (
    SELECT 1 FROM members own JOIN members other ON other.room_id=own.room_id
    JOIN users u ON u.id=other.user_id
    WHERE own.user_id=NEW.id AND u.id<>NEW.id AND (u.puuid=NEW.puuid OR
        (lower(u.riot_id)=lower(NEW.riot_id) AND lower(u.tag_line)=lower(NEW.tag_line)))
)
BEGIN SELECT RAISE(ABORT,'room_game_account_conflict'); END;
