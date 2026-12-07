UPDATE hex_catalog
SET body = json_set(
    body,
    '$.effect', '本局每亲手击杀敌方女性英雄1次，结算伤害增加原始伤害的1.2%，可无限叠加。',
    '$.detail', '同一个英雄可以重复计数，击杀3次就加3.6%。千珏算女性英雄。双方都没有女性英雄时，触发「群雄争霸」，伤害加10%。'
)
WHERE family = 'v15_female_kills' AND json_extract(body, '$.rule.variant') = 'femaleKills';

UPDATE hex_catalog
SET body = json_set(body, '$.name', '打我等于帮我')
WHERE family = 'v15_scars' AND json_extract(body, '$.name') = '伤痕作证';
