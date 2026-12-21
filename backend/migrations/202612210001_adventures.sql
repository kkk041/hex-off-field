ALTER TABLE hex_rounds ADD COLUMN event_city TEXT;
ALTER TABLE hex_rounds ADD COLUMN adventure_state TEXT NOT NULL DEFAULT '{}';
CREATE TABLE adventure_choices (
    round_id INTEGER NOT NULL REFERENCES hex_rounds(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL,
    action TEXT NOT NULL,
    choice INTEGER NOT NULL,
    PRIMARY KEY (round_id, user_id, action)
);
WITH events(id, probability) AS (
  VALUES ('onePiece',5), ('banquet',5), ('treasury',5), ('tournament',3),
         ('emperor',4), ('deathBook',3), ('shuffle',2), ('rebellion',2)
)
INSERT INTO city_settings(id,enabled,probability)
SELECT id, (SELECT COALESCE(SUM(probability),0) FROM city_settings WHERE enabled=1)
           + SUM(probability) OVER (ORDER BY id='onePiece' DESC,id) <= 100, probability FROM events;
