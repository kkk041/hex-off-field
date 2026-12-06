ALTER TABLE users ADD COLUMN puuid TEXT;
ALTER TABLE users ADD COLUMN riot_id TEXT;
ALTER TABLE users ADD COLUMN tag_line TEXT;

CREATE UNIQUE INDEX users_by_puuid ON users(puuid) WHERE puuid IS NOT NULL;
