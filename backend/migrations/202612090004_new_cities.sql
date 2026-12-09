ALTER TABLE hex_rounds ADD COLUMN shared_city TEXT CHECK (shared_city IN ('heartsteel', 'chaos'));

INSERT INTO city_settings (id, enabled, probability)
SELECT 'heartsteel', COALESCE(SUM(probability), 0) <= 90, 10 FROM city_settings WHERE enabled=1;
INSERT INTO city_settings (id, enabled, probability)
SELECT 'chaos', COALESCE(SUM(probability), 0) <= 95, 5 FROM city_settings WHERE enabled=1;
