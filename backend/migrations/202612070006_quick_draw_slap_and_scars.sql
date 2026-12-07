UPDATE hex_catalog
SET body = json_set(body, '$.detail', '按原始伤害计算。加成可以降为负数，变成扣伤害。')
WHERE family = 'v15_quick_draw' AND json_extract(body, '$.rule.variant') = 'quickDraw';

UPDATE hex_catalog
SET body = json_set(body, '$.detail', '直接按赛后面板显示的控制得分计算。比如100点，就加10%原始伤害。')
WHERE family = 'v15_slap' AND json_extract(body, '$.rule.variant') = 'slap';

UPDATE hex_catalog
SET body = json_set(body, '$.name', '肉身成圣')
WHERE family = 'v15_scars' AND json_extract(body, '$.name') IN ('打我等于帮我', '伤痕作证');
