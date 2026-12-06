CREATE INDEX official_history_page ON official_history(user_id,puuid,started_at DESC,game_id DESC);
CREATE INDEX official_history_queue_page ON official_history(user_id,puuid,json_extract(details,'$.queueId'),started_at DESC,game_id DESC);
