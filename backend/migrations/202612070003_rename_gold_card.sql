UPDATE hex_catalog
SET body = json_set(body, '$.name', '富得流油')
WHERE family = 'v13_convert_remaining_gold' AND json_extract(body, '$.name') = '千金一掷';
