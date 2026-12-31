INSERT INTO city_settings (id, enabled, probability)
SELECT 'brassBlast', COALESCE(SUM(probability), 0) <= 95, 5
FROM city_settings
WHERE enabled=1;
