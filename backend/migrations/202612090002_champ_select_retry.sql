ALTER TABLE hex_rounds ADD COLUMN cancelled INTEGER NOT NULL DEFAULT 0 CHECK (cancelled IN (0, 1));
ALTER TABLE hex_rounds ADD COLUMN champ_select_id TEXT;

UPDATE city_settings SET probability = 2 WHERE id = 'dormVsSolo';
