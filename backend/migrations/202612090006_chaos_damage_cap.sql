ALTER TABLE city_settings ADD COLUMN damage_cap_enabled INTEGER NOT NULL DEFAULT 0
    CHECK (damage_cap_enabled IN (0, 1) AND (id = 'chaos' OR damage_cap_enabled = 0));

-- Keep the original rule on previously dealt rounds that may still be awaiting settlement.
ALTER TABLE hex_rounds ADD COLUMN chaos_cap_enabled INTEGER NOT NULL DEFAULT 1
    CHECK (chaos_cap_enabled IN (0, 1));
