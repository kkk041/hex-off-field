ALTER TABLE hex_hands ADD COLUMN predicted_damage INTEGER
    CHECK (predicted_damage BETWEEN 0 AND 9007199254735991);
