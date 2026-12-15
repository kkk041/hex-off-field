UPDATE hex_catalog
SET body = json_set(body,
    '$.effect', '同一房间连续 3 场独占结算伤害最低后，下局选牌会拿到此牌。选中后，本局伤害加35%。',
    '$.detail', '每场至少两人参与伤害排名。并列最低、缺席或结算未完成会打断连输。只统计至少 5 分钟的真实对局。')
WHERE current = 1
  AND json_extract(body, '$.rule.variant') = 'lossStreak';
