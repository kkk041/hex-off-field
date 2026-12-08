UPDATE hex_catalog
SET body = json_set(body, '$.detail', '全房唯一。出门装也算，从8:00开始可以买。打满8分钟后，由房主根据队友的监督结果确认。')
WHERE current = 1 AND family = 'v14_tactic_no_items_eight'
  AND json_extract(body, '$.rule.variant') = 'noItemsEight';
