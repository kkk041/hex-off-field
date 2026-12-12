ALTER TABLE rooms ADD COLUMN farewell_queued INTEGER NOT NULL DEFAULT 0 CHECK (farewell_queued IN (0, 1));
ALTER TABLE hex_rounds ADD COLUMN finale_city TEXT CHECK (finale_city IN ('perfectFarewell', 'totalMadness'));

INSERT INTO city_settings (id, enabled, probability)
SELECT 'totalMadness', COALESCE(SUM(probability), 0) <= 90, 10 FROM city_settings WHERE enabled=1;
