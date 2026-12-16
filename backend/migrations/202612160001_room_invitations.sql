CREATE TABLE room_invitations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    room_id INTEGER NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    sender_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    recipient_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK(status IN ('pending','accepted','declined','expired')),
    CHECK(sender_id <> recipient_id)
) STRICT;
CREATE UNIQUE INDEX room_invitation_pending ON room_invitations(room_id,sender_id,recipient_id) WHERE status='pending';
CREATE INDEX room_invitation_recipient ON room_invitations(recipient_id,status,expires_at);
