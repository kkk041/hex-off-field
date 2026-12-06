ALTER TABLE collectors ADD COLUMN gameflow TEXT
    CHECK (gameflow IS NULL OR json_valid(gameflow));
