ALTER TABLE city_test_draws ADD COLUMN city_id TEXT NOT NULL DEFAULT 'dormVsSolo'
    CHECK (city_id IN ('dormVsSolo', 'heartsteel'));
