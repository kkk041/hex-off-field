-- Immutable selections survive room deletion. No account credentials are copied.
CREATE TABLE hex_pick_events (
    round_id INTEGER NOT NULL,
    user_id INTEGER NOT NULL,
    room_key TEXT NOT NULL,
    room_code TEXT NOT NULL,
    chosen_at INTEGER NOT NULL,
    card_id TEXT NOT NULL,
    options TEXT NOT NULL CHECK(json_valid(options)),
    automatic INTEGER NOT NULL,
    PRIMARY KEY(round_id,user_id)
) STRICT;
CREATE INDEX hex_picks_user_time ON hex_pick_events(user_id,chosen_at);
CREATE INDEX hex_picks_room_time ON hex_pick_events(room_key,chosen_at);
CREATE INDEX hex_picks_time ON hex_pick_events(chosen_at);

INSERT INTO hex_pick_events
SELECT h.round_id,h.user_id,r.room_key,r.code,COALESCE(h.locked_at,d.deadline_at),
    json_extract(h.cards,'$['||(h.selected_slot+CASE WHEN h.refreshed & (1<<h.selected_slot) != 0 THEN 3 ELSE 0 END)||']'),
    json_array(json_extract(h.cards,'$['||(CASE WHEN h.refreshed & 1 != 0 THEN 3 ELSE 0 END)||']'),
               json_extract(h.cards,'$['||(CASE WHEN h.refreshed & 2 != 0 THEN 4 ELSE 1 END)||']'),
               json_extract(h.cards,'$['||(CASE WHEN h.refreshed & 4 != 0 THEN 5 ELSE 2 END)||']')),
    h.automatic
FROM hex_hands h JOIN hex_rounds d ON d.id=h.round_id JOIN rooms r ON r.id=d.room_id
WHERE h.selected_slot IS NOT NULL;

-- Recover earlier settled selections even if their original room was deleted.
-- An unknown candidate set stays empty, never fabricated as three offers.
INSERT OR IGNORE INTO hex_pick_events
SELECT COALESCE(r.hex_round_id,-r.rowid),json_extract(m.value,'$.userId'),r.room_key,r.room_code,g.started_at,
    json_extract(p.value,'$.card.id'),'[]',COALESCE(json_extract(p.value,'$.automatic'),0)
FROM room_match r JOIN match g USING(platform_id,game_id),json_each(r.hex_result,'$.players') p,
    json_each(r.member_snapshot) m
JOIN match_player mp ON mp.platform_id=r.platform_id AND mp.game_id=r.game_id
    AND mp.participant_id=json_extract(p.value,'$.participantId')
    AND mp.puuid=json_extract(m.value,'$.puuid')
WHERE g.platform_id <> 'SIMULATION' AND json_extract(p.value,'$.card.id') IS NOT NULL;

CREATE TRIGGER hex_pick_locked AFTER UPDATE OF selected_slot ON hex_hands
WHEN NEW.selected_slot IS NOT NULL AND OLD.selected_slot IS NULL
BEGIN
    INSERT OR IGNORE INTO hex_pick_events
    SELECT NEW.round_id,NEW.user_id,r.room_key,r.code,COALESCE(NEW.locked_at,d.deadline_at),
        json_extract(NEW.cards,'$['||(NEW.selected_slot+CASE WHEN NEW.refreshed & (1<<NEW.selected_slot) != 0 THEN 3 ELSE 0 END)||']'),
        json_array(json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 1 != 0 THEN 3 ELSE 0 END)||']'),
                   json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 2 != 0 THEN 4 ELSE 1 END)||']'),
                   json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 4 != 0 THEN 5 ELSE 2 END)||']')),
        NEW.automatic
    FROM hex_rounds d JOIN rooms r ON r.id=d.room_id WHERE d.id=NEW.round_id;
END;

CREATE TRIGGER hex_pick_inserted AFTER INSERT ON hex_hands
WHEN NEW.selected_slot IS NOT NULL
BEGIN
    INSERT OR IGNORE INTO hex_pick_events
    SELECT NEW.round_id,NEW.user_id,r.room_key,r.code,COALESCE(NEW.locked_at,d.deadline_at),
        json_extract(NEW.cards,'$['||(NEW.selected_slot+CASE WHEN NEW.refreshed & (1<<NEW.selected_slot) != 0 THEN 3 ELSE 0 END)||']'),
        json_array(json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 1 != 0 THEN 3 ELSE 0 END)||']'),
                   json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 2 != 0 THEN 4 ELSE 1 END)||']'),
                   json_extract(NEW.cards,'$['||(CASE WHEN NEW.refreshed & 4 != 0 THEN 5 ELSE 2 END)||']')),
        NEW.automatic
    FROM hex_rounds d JOIN rooms r ON r.id=d.room_id WHERE d.id=NEW.round_id;
END;
