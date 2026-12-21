CREATE TABLE city_test_draws_new (
    room_id INTEGER PRIMARY KEY REFERENCES rooms(id) ON DELETE CASCADE,
    city_id TEXT NOT NULL DEFAULT 'dormVsSolo' CHECK (city_id IN ('dormVsSolo', 'heartsteel', 'onePiece'))
) STRICT;
INSERT INTO city_test_draws_new SELECT room_id, city_id FROM city_test_draws;
DROP TABLE city_test_draws;
ALTER TABLE city_test_draws_new RENAME TO city_test_draws;
