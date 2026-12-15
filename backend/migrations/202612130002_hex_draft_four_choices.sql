-- Keep the six existing indices. New hands append the fixed fun card at index 6.
CREATE TABLE hex_hands_new (
    round_id INTEGER NOT NULL REFERENCES hex_rounds(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id),
    cards TEXT NOT NULL CHECK (json_valid(cards) AND json_array_length(cards) IN (6, 7)),
    refreshed INTEGER NOT NULL DEFAULT 0 CHECK (refreshed BETWEEN 0 AND 7),
    selected_slot INTEGER CHECK (selected_slot BETWEEN 0 AND 2 OR (selected_slot = 3 AND json_array_length(cards) = 7)),
    automatic INTEGER NOT NULL DEFAULT 0 CHECK (automatic IN (0, 1)),
    locked_at INTEGER,
    target_user_id INTEGER REFERENCES users(id),
    puuid_at_deal TEXT,
    binding_card_id TEXT REFERENCES hex_catalog(id),
    PRIMARY KEY (round_id, user_id)
) STRICT;
INSERT INTO hex_hands_new (round_id,user_id,cards,refreshed,selected_slot,automatic,locked_at,target_user_id,puuid_at_deal,binding_card_id)
SELECT round_id,user_id,cards,refreshed,selected_slot,automatic,locked_at,target_user_id,puuid_at_deal,binding_card_id FROM hex_hands;
DROP TABLE hex_hands;
ALTER TABLE hex_hands_new RENAME TO hex_hands;
CREATE INDEX hex_hands_pending ON hex_hands(round_id) WHERE selected_slot IS NULL;

CREATE TABLE hex_binding_invites_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    round_id INTEGER NOT NULL UNIQUE REFERENCES hex_rounds(id) ON DELETE CASCADE,
    sender_id INTEGER NOT NULL REFERENCES members(user_id) ON DELETE CASCADE,
    target_id INTEGER NOT NULL REFERENCES members(user_id) ON DELETE CASCADE,
    slot INTEGER NOT NULL CHECK (slot BETWEEN 0 AND 3),
    card_id TEXT NOT NULL,
    declined INTEGER NOT NULL DEFAULT 0 CHECK (declined IN (0, 1)),
    expires_at INTEGER,
    CHECK (sender_id <> target_id)
) STRICT;
INSERT INTO hex_binding_invites_new (id,round_id,sender_id,target_id,slot,card_id,declined,expires_at)
SELECT id,round_id,sender_id,target_id,slot,card_id,declined,expires_at FROM hex_binding_invites;
INSERT INTO sqlite_sequence (name,seq)
SELECT 'hex_binding_invites_new', seq FROM sqlite_sequence WHERE name='hex_binding_invites'
  AND NOT EXISTS (SELECT 1 FROM sqlite_sequence WHERE name='hex_binding_invites_new');
UPDATE sqlite_sequence SET seq = max(seq, COALESCE((SELECT seq FROM sqlite_sequence WHERE name='hex_binding_invites'), 0))
WHERE name='hex_binding_invites_new';
DROP TABLE hex_binding_invites;
ALTER TABLE hex_binding_invites_new RENAME TO hex_binding_invites;

CREATE TRIGGER hex_pick_locked AFTER UPDATE OF selected_slot ON hex_hands
WHEN NEW.selected_slot IS NOT NULL AND OLD.selected_slot IS NULL
BEGIN
    INSERT OR IGNORE INTO hex_pick_events
    SELECT NEW.round_id,NEW.user_id,r.room_key,r.code,COALESCE(NEW.locked_at,d.deadline_at),
        json_extract(NEW.cards,'$['||(CASE WHEN NEW.selected_slot=3 THEN 6 ELSE NEW.selected_slot+CASE WHEN NEW.refreshed & (1<<NEW.selected_slot) != 0 THEN 3 ELSE 0 END END)||']'),
        CASE WHEN json_array_length(NEW.cards)=7 THEN json_insert(json_array(json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 1 != 0 THEN 3 ELSE 0 END)||']'),
                   json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 2 != 0 THEN 4 ELSE 1 END)||']'),
                   json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 4 != 0 THEN 5 ELSE 2 END)||']')), '$[#]', json_extract(NEW.cards,'$[6]'))
             ELSE json_array(json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 1 != 0 THEN 3 ELSE 0 END)||']'),
                   json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 2 != 0 THEN 4 ELSE 1 END)||']'),
                   json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 4 != 0 THEN 5 ELSE 2 END)||']')) END,
        NEW.automatic
    FROM hex_rounds d JOIN rooms r ON r.id=d.room_id WHERE d.id=NEW.round_id;
END;

CREATE TRIGGER hex_pick_inserted AFTER INSERT ON hex_hands
WHEN NEW.selected_slot IS NOT NULL
BEGIN
    INSERT OR IGNORE INTO hex_pick_events
    SELECT NEW.round_id,NEW.user_id,r.room_key,r.code,COALESCE(NEW.locked_at,d.deadline_at),
        json_extract(NEW.cards,'$['||(CASE WHEN NEW.selected_slot=3 THEN 6 ELSE NEW.selected_slot+CASE WHEN NEW.refreshed & (1<<NEW.selected_slot) != 0 THEN 3 ELSE 0 END END)||']'),
        CASE WHEN json_array_length(NEW.cards)=7 THEN json_insert(json_array(json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 1 != 0 THEN 3 ELSE 0 END)||']'),
                   json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 2 != 0 THEN 4 ELSE 1 END)||']'),
                   json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 4 != 0 THEN 5 ELSE 2 END)||']')), '$[#]', json_extract(NEW.cards,'$[6]'))
             ELSE json_array(json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 1 != 0 THEN 3 ELSE 0 END)||']'),
                   json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 2 != 0 THEN 4 ELSE 1 END)||']'),
                   json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 4 != 0 THEN 5 ELSE 2 END)||']')) END,
        NEW.automatic
    FROM hex_rounds d JOIN rooms r ON r.id=d.room_id WHERE d.id=NEW.round_id;
END;

CREATE TRIGGER hex_pick_bound AFTER UPDATE OF binding_card_id ON hex_hands
WHEN NEW.binding_card_id IS NOT NULL AND OLD.binding_card_id IS NULL
BEGIN
    INSERT INTO hex_pick_events (round_id,user_id,room_key,room_code,chosen_at,card_id,options,automatic)
    SELECT NEW.round_id,NEW.user_id,r.room_key,r.code,NEW.locked_at,NEW.binding_card_id,'[]',0
    FROM hex_rounds d JOIN rooms r ON r.id=d.room_id WHERE d.id=NEW.round_id
    ON CONFLICT(round_id,user_id) DO UPDATE SET
        chosen_at=excluded.chosen_at, card_id=excluded.card_id, options=excluded.options, automatic=excluded.automatic;
END;
