-- The legacy column is NOT NULL. Rebellion is triggered by match history only.
UPDATE city_settings
SET probability = CASE WHEN id = 'rebellion' THEN 0 ELSE 5 END
WHERE id <> 'dormVsSolo';
