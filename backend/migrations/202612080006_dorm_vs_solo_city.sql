ALTER TABLE hex_rounds ADD COLUMN city_solo_user_id INTEGER;

INSERT INTO city_settings (id, enabled, probability) VALUES ('dormVsSolo', 1, 10);

CREATE TABLE city_test_draws (
    room_id INTEGER PRIMARY KEY REFERENCES rooms(id) ON DELETE CASCADE
) STRICT;
