UPDATE hex_catalog
SET body = json_set(body, '$.detail', replace(json_extract(body, '$.detail'),
    '巴德、艾翁可触发', '巴德、艾翁、塔里克、洛可触发'))
WHERE current = 1
  AND instr(json_extract(body, '$.detail'), '巴德、艾翁可触发') > 0;
