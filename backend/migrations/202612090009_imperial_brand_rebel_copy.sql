UPDATE hex_catalog
SET body = json_set(body, '$.detail', '全房唯一，锁定即生效。鞋子、散件、消耗品和撤销的购买不计。赛后由房主确认，达标给臣子加5%伤害，否则扣8%。按臣子的结算伤害计算，加扣分向下取整。若臣子未达标，且继续参加同一房间的下一场对局，就会被打上「反贼」标签，供众人群起讨伐。')
WHERE json_extract(body, '$.rule.variant') = 'imperialBrand';
