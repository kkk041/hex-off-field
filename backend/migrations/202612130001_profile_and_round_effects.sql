ALTER TABLE users ADD COLUMN avatar_blob BLOB;
ALTER TABLE users ADD COLUMN avatar_updated_at INTEGER;
ALTER TABLE hex_rounds ADD COLUMN burst_city INTEGER NOT NULL DEFAULT 0 CHECK (burst_city IN (0,1));
INSERT INTO city_settings (id, enabled, probability)
SELECT 'quickRefine', COALESCE(SUM(probability), 0) <= 90, 10 FROM city_settings WHERE enabled=1;

CREATE TABLE match_claim_votes (
    room_key TEXT NOT NULL,
    platform_id TEXT NOT NULL,
    game_id TEXT NOT NULL,
    deadline INTEGER NOT NULL,
    PRIMARY KEY (room_key, platform_id, game_id)
);
CREATE INDEX match_claim_deadline ON match_claim_votes(deadline);

CREATE TABLE damage_loans (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    source_platform TEXT NOT NULL,
    source_game TEXT NOT NULL,
    source_started_at INTEGER NOT NULL,
    repayment_platform TEXT,
    repayment_game TEXT,
    PRIMARY KEY (user_id, source_platform, source_game)
);
CREATE UNIQUE INDEX one_outstanding_damage_loan ON damage_loans(user_id) WHERE repayment_game IS NULL;
CREATE UNIQUE INDEX unique_damage_loan_repayment ON damage_loans(user_id, repayment_platform, repayment_game) WHERE repayment_game IS NOT NULL;
