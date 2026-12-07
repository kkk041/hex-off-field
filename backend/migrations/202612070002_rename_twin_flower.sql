UPDATE hex_catalog
SET body = json_set(body, '$.name', '双生花')
WHERE family = 'v12_team_twin' AND json_extract(body, '$.name') = '连体婴儿';
