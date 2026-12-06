ALTER TABLE collectors ADD COLUMN heartbeat_at INTEGER;
ALTER TABLE collectors ADD COLUMN lcu_status TEXT CHECK (lcu_status IN ('ready', 'waitingForLol', 'accountMismatch'));
