CREATE TABLE city_settings (
    id TEXT PRIMARY KEY,
    enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    probability INTEGER NOT NULL CHECK (probability BETWEEN 0 AND 100)
) STRICT;

INSERT INTO city_settings (id, enabled, probability) VALUES ('littleK', 1, 10);
