UPDATE hex_catalog
SET body = json_set(body, '$.detail', replace(json_extract(body, '$.detail'),
    '烈娜塔、米利欧可触发', '烈娜塔、米利欧、巴德、艾翁可触发'))
WHERE current = 1
  AND instr(json_extract(body, '$.detail'), '烈娜塔、米利欧可触发') > 0;
