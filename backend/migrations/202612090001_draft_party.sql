-- A round confirmed in champion select keeps the same roster through settlement.
ALTER TABLE hex_rounds ADD COLUMN party_confirmed INTEGER NOT NULL DEFAULT 0 CHECK (party_confirmed IN (0, 1));
ALTER TABLE hex_rounds ADD COLUMN party_started INTEGER NOT NULL DEFAULT 0 CHECK (party_started IN (0, 1));
