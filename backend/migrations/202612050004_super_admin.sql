ALTER TABLE users ADD COLUMN is_super_admin INTEGER NOT NULL DEFAULT 0 CHECK(is_super_admin IN (0,1));
CREATE UNIQUE INDEX unique_super_admin ON users(is_super_admin) WHERE is_super_admin=1;
