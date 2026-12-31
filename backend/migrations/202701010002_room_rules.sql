CREATE TABLE room_card_blocks(
 room_id INTEGER NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
 family TEXT NOT NULL, PRIMARY KEY(room_id,family)
);
CREATE TABLE room_city_rules(
 room_id INTEGER NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
 city TEXT NOT NULL, enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
 probability INTEGER CHECK(probability BETWEEN 0 AND 100), PRIMARY KEY(room_id,city)
);
