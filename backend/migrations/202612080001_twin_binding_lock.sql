-- A binding equips a card outside the recipient's dealt options.
ALTER TABLE hex_hands ADD COLUMN binding_card_id TEXT REFERENCES hex_catalog(id);

UPDATE hex_catalog
SET body = json_set(body, '$.detail', '全房唯一。队友同意后，两人都锁定双生花并替换原有海克斯。伤害互动结算后取均值，向下取整。若均值为本局房间最低（含并列），两人各受双倍惩罚。')
WHERE current = 1 AND family = 'v12_team_twin'
  AND json_extract(body, '$.rule.variant') = 'twin';

-- A consented binding is an equipped card, not a card offered in the recipient's hand.
CREATE TRIGGER hex_pick_bound AFTER UPDATE OF binding_card_id ON hex_hands
WHEN NEW.binding_card_id IS NOT NULL AND OLD.binding_card_id IS NULL
BEGIN
    INSERT INTO hex_pick_events (round_id,user_id,room_key,room_code,chosen_at,card_id,options,automatic)
    SELECT NEW.round_id,NEW.user_id,r.room_key,r.code,NEW.locked_at,NEW.binding_card_id,'[]',0
    FROM hex_rounds d JOIN rooms r ON r.id=d.room_id WHERE d.id=NEW.round_id
    ON CONFLICT(round_id,user_id) DO UPDATE SET
        chosen_at=excluded.chosen_at, card_id=excluded.card_id, options=excluded.options, automatic=excluded.automatic;
END;
