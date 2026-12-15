UPDATE hex_catalog
SET enabled = 0
WHERE current = 1
  AND family IN ('enchanter_push', 'enchanter_sustain', 'enchanter_backline', 'enchanter_control');

UPDATE hex_catalog
SET body = json_set(body, '$.detail', replace(json_extract(body, '$.detail'),
    '娜美、悠米、烈娜塔、米利欧可触发', '娜美、赛娜、悠米、烈娜塔、米利欧可触发'))
WHERE current = 1
  AND instr(json_extract(body, '$.detail'), '娜美、悠米、烈娜塔、米利欧可触发') > 0;

UPDATE hex_catalog
SET body = json_set(body, '$.detail', replace(json_extract(body, '$.detail'),
    '获得局外海克斯作者的认可。', '获得局外海克斯作者的认可，本局可以不必C。'))
WHERE current = 1
  AND json_extract(body, '$.rule.kind') = 'milestone'
  AND json_extract(body, '$.rule.variant') = 'winStreak'
  AND instr(json_extract(body, '$.detail'), '获得局外海克斯作者的认可。') > 0;
