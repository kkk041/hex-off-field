ALTER TABLE hex_rounds ADD COLUMN rebel_user_id INTEGER;
ALTER TABLE hex_rounds ADD COLUMN simulation INTEGER NOT NULL DEFAULT 0 CHECK (simulation IN (0, 1));
