-- 黄铜爆音来自英雄联盟局内海克斯，不应出现在同桌的局外发牌池。
UPDATE hex_catalog
SET enabled=0
WHERE id='v16_city_brass_blast' AND current=1;
