ALTER TABLE users ADD COLUMN verified_email TEXT COLLATE NOCASE;
CREATE UNIQUE INDEX users_verified_email ON users(verified_email) WHERE verified_email IS NOT NULL;
