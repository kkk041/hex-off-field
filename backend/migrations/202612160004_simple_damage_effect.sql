-- Replacing the checked column preserves users and all foreign-key references.
ALTER TABLE users RENAME COLUMN lowest_damage_effect TO lowest_damage_effect_legacy;
ALTER TABLE users ADD COLUMN lowest_damage_effect TEXT NOT NULL DEFAULT 'simple'
    CHECK (lowest_damage_effect IN ('simple', 'chains'));
UPDATE users SET lowest_damage_effect = CASE
    WHEN lowest_damage_effect_legacy = 'chains' THEN 'chains' ELSE 'simple' END;
ALTER TABLE users DROP COLUMN lowest_damage_effect_legacy;
