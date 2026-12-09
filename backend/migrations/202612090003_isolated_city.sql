-- Keep the announced bonus for rounds created before this rule change.
ALTER TABLE hex_rounds ADD COLUMN isolated_city INTEGER NOT NULL DEFAULT 0 CHECK (isolated_city IN (0, 1));
