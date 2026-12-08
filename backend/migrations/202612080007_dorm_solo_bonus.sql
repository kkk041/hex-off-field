-- Existing rounds retain the bonus announced when their cards were dealt.
ALTER TABLE hex_rounds ADD COLUMN reduced_city_bonus INTEGER NOT NULL DEFAULT 0 CHECK (reduced_city_bonus IN (0, 1));
