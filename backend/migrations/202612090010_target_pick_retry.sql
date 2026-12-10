-- One shared recovery window per round when an attempted target pick is closed by game start.
ALTER TABLE hex_rounds ADD COLUMN target_pick_retry_used INTEGER NOT NULL DEFAULT 0 CHECK (target_pick_retry_used IN (0, 1));
