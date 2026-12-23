-- Keep the configured probability and respect the room's total probability budget.
UPDATE city_settings
SET enabled = 1
WHERE id = 'quickRefine' AND probability > 0
  AND probability + (SELECT COALESCE(SUM(probability), 0) FROM city_settings
                     WHERE enabled = 1 AND id <> 'quickRefine') <= 100;
