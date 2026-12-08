-- Preserve the initial deadline for matching a draft to its game after an extension.
ALTER TABLE hex_rounds ADD COLUMN original_deadline_at INTEGER;
ALTER TABLE hex_binding_invites ADD COLUMN expires_at INTEGER;
