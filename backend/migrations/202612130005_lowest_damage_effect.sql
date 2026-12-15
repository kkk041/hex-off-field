ALTER TABLE users ADD COLUMN lowest_damage_effect TEXT NOT NULL DEFAULT 'chains'
    CHECK (lowest_damage_effect IN ('chains', 'ghostTear'));
