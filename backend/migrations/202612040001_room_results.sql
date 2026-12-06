ALTER TABLE hex_hands ADD COLUMN locked_at INTEGER;
ALTER TABLE hex_hands ADD COLUMN target_user_id INTEGER REFERENCES users(id);
ALTER TABLE hex_hands ADD COLUMN puuid_at_deal TEXT;

-- Older rounds only have a deadline. Use it as the latest possible lock time.
UPDATE hex_hands SET locked_at = (SELECT deadline_at FROM hex_rounds WHERE id = round_id)
WHERE selected_slot IS NOT NULL;

ALTER TABLE room_match ADD COLUMN hex_round_id INTEGER;
ALTER TABLE room_match ADD COLUMN hex_result TEXT CHECK (hex_result IS NULL OR json_valid(hex_result));
CREATE UNIQUE INDEX room_match_round ON room_match(hex_round_id) WHERE hex_round_id IS NOT NULL;
