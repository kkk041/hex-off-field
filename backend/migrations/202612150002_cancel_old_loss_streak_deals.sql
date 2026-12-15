-- Old builds could randomly deal this card, including as a hidden replacement.
CREATE TEMP TABLE stale_loss_streak_rounds AS
SELECT r.id, r.room_id, r.finale_city
FROM hex_rounds r
WHERE r.cancelled = 0 AND r.party_started = 0
  AND r.id = (SELECT max(id) FROM hex_rounds WHERE room_id = r.room_id)
  AND NOT EXISTS (SELECT 1 FROM room_match WHERE hex_round_id = r.id)
  AND EXISTS (
    SELECT 1 FROM hex_hands h, json_each(h.cards) offer
    JOIN hex_catalog c ON c.id = offer.value
    WHERE h.round_id = r.id AND json_extract(c.body, '$.rule.variant') = 'lossStreak'
  );

UPDATE rooms SET farewell_queued = 1
WHERE id IN (SELECT room_id FROM stale_loss_streak_rounds WHERE finale_city = 'perfectFarewell');

UPDATE hex_rounds SET cancelled = 1
WHERE id IN (SELECT id FROM stale_loss_streak_rounds);

DELETE FROM hex_pick_events
WHERE round_id IN (SELECT id FROM stale_loss_streak_rounds);

DROP TABLE stale_loss_streak_rounds;
