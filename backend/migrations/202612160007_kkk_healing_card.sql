ALTER TABLE users ADD COLUMN force_healing_card INTEGER NOT NULL DEFAULT 0 CHECK(force_healing_card IN (0,1));
