CREATE TABLE friend_id_sequence (
    next_id INTEGER NOT NULL CHECK (next_id >= 0)
) STRICT;

INSERT INTO friend_id_sequence(next_id)
SELECT COALESCE(MAX(friend_id)+1,0) FROM users;
