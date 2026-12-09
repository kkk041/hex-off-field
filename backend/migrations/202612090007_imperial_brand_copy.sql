UPDATE hex_catalog
SET body = json_set(body, '$.effect', '指定一名队友打上臣子烙印。臣子需要在第二件成装买骑士之誓，达成加5%伤害，否则扣8%。')
WHERE json_extract(body, '$.rule.variant') = 'imperialBrand'
  AND json_extract(body, '$.effect') = '指定一名队友打上臣子烙印。第二件成装买骑士之誓加5%伤害，否则扣8%。';
