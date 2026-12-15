UPDATE hex_catalog
SET body = json_set(body,
    '$.effect', '同一房间连续 5 场独占伤害第一后，下局选牌会拿到此牌。选中后，本局伤害加50%。',
    '$.detail', '获得局外海克斯作者的认可，本局可以不必C。按同一房间最近五场的结算伤害判定，每场至少两人参赛。并列、缺席或结算未完成会打断连胜。')
WHERE current = 1
  AND family = 'win_streak'
  AND json_extract(body, '$.rule.variant') = 'winStreak';
