UPDATE hex_catalog
SET body = json_set(body, '$.name', '让你一件装备')
WHERE family = 'v14_tactic_five_items' AND json_extract(body, '$.name') = '让你一件';
