use crate::{
    city::{self, CitySettings},
    draft::{Card, LEGACY_CARDS, catalog_status},
    store::{Store, now},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Row, SqliteConnection};

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Page {
    pub search: Option<String>,
    pub page: Option<i64>,
    pub user_id: Option<i64>,
}
impl Page {
    fn offset(&self) -> i64 {
        self.page.unwrap_or(0).clamp(0, 1_000_000) * 30
    }
    fn pattern(&self) -> String {
        format!(
            "%{}%",
            self.search
                .as_deref()
                .unwrap_or("")
                .chars()
                .take(100)
                .collect::<String>()
        )
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CardEdit {
    pub id: Option<String>,
    pub enabled: bool,
    pub card: Card,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AccountEdit {
    pub disabled: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PermissionEdit {
    pub is_admin: bool,
}
fn decode(s: String) -> Result<Value, sqlx::Error> {
    serde_json::from_str(&s).map_err(|e| sqlx::Error::Decode(Box::new(e)))
}
async fn audit(
    tx: &mut SqliteConnection,
    actor: i64,
    action: &str,
    subject: &str,
    details: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO admin_audit(actor_id,action,subject,details,created_at) VALUES(?,?,?,?,?)",
    )
    .bind(actor)
    .bind(action)
    .bind(subject)
    .bind(details.to_string())
    .bind(now())
    .execute(tx)
    .await?;
    Ok(())
}
impl Store {
    pub(crate) async fn save_city_settings(
        &self, actor: i64, id: &str, after: CitySettings,
    ) -> Result<Option<CitySettings>, sqlx::Error> {
        let mut tx = self.room_write().await?;
        let before = city::settings(&mut *tx, id).await?;
        if let Some(probability) = after.probability.filter(|_| after.enabled) {
            let other_total: i64 = sqlx::query_scalar(
                "SELECT COALESCE(SUM(probability), 0) FROM city_settings WHERE enabled=1 AND id<>'rebellion' AND id<>?",
            ).bind(id).fetch_one(&mut *tx).await?;
            if other_total + i64::from(probability) > 100 {
                return Ok(None);
            }
        }
        if after != before {
            sqlx::query("UPDATE city_settings SET enabled=?, probability=?, damage_cap_enabled=? WHERE id=?")
                .bind(after.enabled)
                .bind(after.probability.unwrap_or(0))
                .bind(after.damage_cap_enabled)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            audit(&mut tx, actor, "city.settings", id, json!({"before":before,"after":after})).await?;
        }
        tx.commit().await?;
        Ok(Some(after))
    }

    pub(crate) async fn enable_admin_card(&self, actor: i64, id: &str) -> Result<bool, sqlx::Error> {
        let mut tx = self.room_write().await?;
        let current: Option<(String, bool)> = sqlx::query_as(
            "SELECT family,enabled FROM hex_catalog WHERE id=? AND current=1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((family, enabled)) = current else { return Ok(false) };
        if catalog_status(&family, Some(enabled)) == "retired" {
            return Ok(false);
        }
        if !enabled {
            sqlx::query("UPDATE hex_catalog SET enabled=1 WHERE id=? AND current=1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            audit(&mut tx, actor, "card.enable", id, json!({"enabled": true})).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    pub(crate) async fn bootstrap_super_admin(&self, username: &str) -> Result<bool, sqlx::Error> {
        let mut tx = self.room_write().await?;
        let existing: Option<i64> =
            sqlx::query_scalar("SELECT id FROM users WHERE is_super_admin=1")
                .fetch_optional(&mut *tx)
                .await?;
        if existing.is_some() {
            return Ok(false);
        }
        let id: Option<i64> = sqlx::query_scalar("SELECT id FROM users WHERE username=?")
            .bind(username)
            .fetch_optional(&mut *tx)
            .await?;
        let Some(id) = id else { return Ok(false) };
        sqlx::query("UPDATE users SET is_admin=0 WHERE id<>?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE users SET is_super_admin=1,is_admin=1,disabled=0 WHERE id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        audit(
            &mut tx,
            id,
            "account.bootstrap_super",
            &id.to_string(),
            json!({"source":"server CLI"}),
        )
        .await?;
        tx.commit().await?;
        Ok(true)
    }
    pub(crate) async fn admin_permission(
        &self,
        actor: i64,
        user: i64,
        enabled: bool,
    ) -> Result<bool, sqlx::Error> {
        let mut tx = self.room_write().await?;
        let authorized: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM users WHERE id=? AND is_super_admin=1 AND disabled=0)",
        )
        .bind(actor)
        .fetch_one(&mut *tx)
        .await?;
        if !authorized {
            return Ok(false);
        }
        let before: Option<bool> = sqlx::query_scalar(
            "SELECT is_admin FROM users WHERE id=? AND is_super_admin=0 AND disabled=0",
        )
        .bind(user)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(before) = before else {
            return Ok(false);
        };
        sqlx::query("UPDATE users SET is_admin=? WHERE id=?")
            .bind(enabled)
            .bind(user)
            .execute(&mut *tx)
            .await?;
        audit(
            &mut tx,
            actor,
            "account.permission",
            &user.to_string(),
            json!({"before":before,"isAdmin":enabled}),
        )
        .await?;
        tx.commit().await?;
        Ok(true)
    }
    pub(crate) async fn admin_overview(&self) -> Result<Value, sqlx::Error> {
        let counts:String=sqlx::query_scalar("SELECT json_object('users',(SELECT count(*) FROM users),'games',(SELECT count(*) FROM room_match),'history',(SELECT count(*) FROM official_history),'cards',(SELECT count(*) FROM hex_catalog WHERE current=1 AND enabled=1),'fun',(SELECT count(*) FROM hex_catalog WHERE current=1 AND enabled=1 AND json_extract(body,'$.category')='趣味'))").fetch_one(&self.0).await?;
        let cards:Vec<String>=sqlx::query_scalar("SELECT json_object('id',id,'family',family,'version',version,'enabled',json(CASE enabled WHEN 1 THEN 'true' ELSE 'false' END),'card',json(body),'createdAt',created_at) FROM hex_catalog WHERE current=1 ORDER BY family").fetch_all(&self.0).await?;
        let logs:Vec<String>=sqlx::query_scalar("SELECT json_object('id',a.id,'actor',u.nickname,'action',a.action,'subject',a.subject,'details',json(a.details),'createdAt',a.created_at) FROM admin_audit a JOIN users u ON u.id=a.actor_id ORDER BY a.id DESC LIMIT 50").fetch_all(&self.0).await?;
        let options: Vec<_> = crate::draft::CARDS
            .iter()
            .chain(crate::draft::BALANCE_REVISIONS.iter().map(|r| &r.card))
            .map(|c| {
                let category = &c.category;
                json!({"rule":c.rule,"label":c.effect,"category":category})
            })
            .collect();
        let mut cards = cards.into_iter().map(decode).collect::<Result<Vec<_>, _>>()?;
        for entry in &mut cards {
            let family = entry["family"].as_str().unwrap_or_default();
            entry["status"] = json!(catalog_status(family, entry["enabled"].as_bool()));
        }
        for card in LEGACY_CARDS.iter() {
            if !cards.iter().any(|entry| entry["family"].as_str() == Some(&card.id)) {
                cards.push(json!({
                    "id": card.id, "family": card.id, "enabled": false,
                    "status": "retired", "card": card,
                }));
            }
        }
        Ok(json!({"counts":decode(counts)?,"cards":cards,
            "audit":logs.into_iter().map(decode).collect::<Result<Vec<_>,_>>()?,"ruleOptions":options}))
    }
    pub(crate) async fn set_healing_card(&self, actor: i64, user: i64, enabled: bool) -> Result<bool, sqlx::Error> {
        let mut tx = self.room_write().await?;
        let before: Option<bool> = sqlx::query_scalar("SELECT force_healing_card FROM users WHERE id=? AND username='admin'")
            .bind(user).fetch_optional(&mut *tx).await?;
        let Some(before) = before else { return Ok(false); };
        if before != enabled {
            sqlx::query("UPDATE users SET force_healing_card=? WHERE id=?")
                .bind(enabled).bind(user).execute(&mut *tx).await?;
            audit(&mut tx, actor, "account.healing_card", &user.to_string(), json!({"before":before,"enabled":enabled})).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    pub(crate) async fn admin_users(&self, page: &Page) -> Result<Value, sqlx::Error> {
        let pattern = page.pattern();
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM users WHERE username LIKE ? OR nickname LIKE ? OR riot_id LIKE ?",
        )
        .bind(&pattern)
        .bind(&pattern)
        .bind(&pattern)
        .fetch_one(&self.0)
        .await?;
        let rows:Vec<String>=sqlx::query_scalar("SELECT json_object('id',u.id,'username',username,'nickname',nickname,'riotId',CASE WHEN riot_id IS NULL THEN NULL ELSE riot_id||'#'||tag_line END,'pendingRiotId',CASE WHEN pending_name IS NULL THEN NULL ELSE pending_name||'#'||pending_tag END,'bindingError',binding_error,'identityVerified',u.puuid IS NOT NULL,'isAdmin',is_admin,'isSuperAdmin',is_super_admin,'disabled',disabled,'createdAt',created_at,'lastLoginAt',last_login_at,'room',(SELECT r.code FROM members m JOIN rooms r ON r.id=m.room_id WHERE m.user_id=u.id),'games',(SELECT count(*) FROM room_match r WHERE EXISTS(SELECT 1 FROM json_each(r.member_snapshot) x WHERE json_extract(x.value,'$.userId')=u.id)),'history',(SELECT count(*) FROM official_history h WHERE h.user_id=u.id)) FROM users u WHERE username LIKE ? OR nickname LIKE ? OR riot_id LIKE ? ORDER BY u.id DESC LIMIT 30 OFFSET ?").bind(&pattern).bind(&pattern).bind(&pattern).bind(page.offset()).fetch_all(&self.0).await?;
        Ok(
            json!({"total":count,"items":rows.into_iter().map(decode).collect::<Result<Vec<_>,_>>()?}),
        )
    }
    pub(crate) async fn admin_games(&self, page: &Page) -> Result<Value, sqlx::Error> {
        let uid = page.user_id;
        let count:i64=sqlx::query_scalar("SELECT count(*) FROM room_match r WHERE (? IS NULL OR EXISTS(SELECT 1 FROM json_each(r.member_snapshot) x WHERE json_extract(x.value,'$.userId')=?))").bind(uid).bind(uid).fetch_one(&self.0).await?;
        let rows:Vec<String>=sqlx::query_scalar("SELECT json_object('roomKey',r.room_key,'roomCode',r.room_code,'platformId',g.platform_id,'gameId',g.game_id,'startedAt',g.started_at,'duration',g.duration_seconds,'gameMode',g.game_mode,'members',json(r.member_snapshot),'roundId',r.hex_round_id,'settlement',json(r.hex_result)) FROM room_match r JOIN match g USING(platform_id,game_id) WHERE (? IS NULL OR EXISTS(SELECT 1 FROM json_each(r.member_snapshot) x WHERE json_extract(x.value,'$.userId')=?)) ORDER BY g.started_at DESC,r.rowid DESC LIMIT 30 OFFSET ?").bind(uid).bind(uid).bind(page.offset()).fetch_all(&self.0).await?;
        Ok(
            json!({"total":count,"items":rows.into_iter().map(decode).collect::<Result<Vec<_>,_>>()?}),
        )
    }
    pub(crate) async fn admin_game(
        &self,
        room: &str,
        platform: &str,
        game: &str,
    ) -> Result<Option<Value>, sqlx::Error> {
        let saved:Option<String>=sqlx::query_scalar("SELECT json_object('roomCode',room_code,'teamId',owner_player_team_id,'members',json(member_snapshot),'roundId',hex_round_id,'settlement',json(hex_result)) FROM room_match WHERE room_key=? AND platform_id=? AND game_id=?").bind(room).bind(platform).bind(game).fetch_optional(&self.0).await?;
        let Some(saved) = saved else { return Ok(None) };
        let rows:Vec<String>=sqlx::query_scalar("SELECT json_object('participantId',participant_id,'gameName',game_name,'championId',champion_id,'teamId',team_id,'stats',json(stats_json)) FROM match_player WHERE platform_id=? AND game_id=? ORDER BY team_id,champion_damage DESC").bind(platform).bind(game).fetch_all(&self.0).await?;
        let mut value = decode(saved)?;
        value["players"] = json!(
            rows.into_iter()
                .map(decode)
                .collect::<Result<Vec<_>, _>>()?
        );
        Ok(Some(value))
    }
    pub(crate) async fn admin_account_detail(
        &self,
        user: i64,
        page: &Page,
    ) -> Result<Value, sqlx::Error> {
        let history:Vec<String>=sqlx::query_scalar("SELECT json_object('platformId',platform_id,'gameId',game_id,'startedAt',started_at,'details',json(details)) FROM official_history WHERE user_id=? ORDER BY started_at DESC,game_id DESC LIMIT 30 OFFSET ?").bind(user).bind(page.offset()).fetch_all(&self.0).await?;
        // Room rows can be deleted when everybody leaves; immutable room_match snapshots retain settled picks.
        let hands:Vec<String>=sqlx::query_scalar("SELECT json_object('roundId',h.round_id,'cards',json(h.cards),'selectedSlot',h.selected_slot,'refreshed',h.refreshed,'automatic',h.automatic,'lockedAt',h.locked_at,'roomCode',r.code) FROM hex_hands h JOIN hex_rounds d ON d.id=h.round_id JOIN rooms r ON r.id=d.room_id WHERE h.user_id=? ORDER BY h.round_id DESC LIMIT 30").bind(user).fetch_all(&self.0).await?;
        let mut hands = hands
            .into_iter()
            .map(decode)
            .collect::<Result<Vec<_>, _>>()?;
        let mut connection = self.0.acquire().await?;
        for hand in &mut hands {
            let mut options = Vec::new();
            let refreshed = hand["refreshed"].as_i64().unwrap_or(0);
            let card_count = hand["cards"].as_array().map_or(0, Vec::len);
            for slot in crate::draft::visible_slots(card_count) {
                let index = crate::draft::card_index(slot, refreshed);
                if let Some(id) = hand["cards"].get(index).and_then(Value::as_str) {
                    options.push(crate::draft::saved_card(&mut connection, id).await?);
                }
            }
            hand["selectedCard"] = hand["selectedSlot"]
                .as_u64()
                .and_then(|slot| options.get(slot as usize))
                .map(|card| json!(card))
                .unwrap_or(Value::Null);
            hand["options"] = json!(options);
        }
        let (force_healing_card, healing_card_available): (bool, bool) = sqlx::query_as("SELECT force_healing_card,username='admin' FROM users WHERE id=?")
            .bind(user).fetch_one(&mut *connection).await?;
        Ok(json!({"history":history.into_iter().map(decode).collect::<Result<Vec<_>,_>>()?,"hands":hands,"forceHealingCard":force_healing_card,"healingCardAvailable":healing_card_available}))
    }
    pub(crate) async fn admin_save_card(
        &self,
        actor: i64,
        edit: CardEdit,
    ) -> Result<Result<String, &'static str>, sqlx::Error> {
        let mut card = edit.card;
        // Publishing creates a new version. Saved historical card bodies are
        // untouched, while all newly published effects use percentage rules.
        match card.rule.as_mut() {
            Some(crate::hex_rules::Rule::Conversion {
                cap, absolute_cap, ..
            }) if (0..=8000).contains(absolute_cap) => {
                *absolute_cap = 0;
                *cap = 0.0;
            }
            Some(crate::hex_rules::Rule::Interaction { variant }) if variant == "mercy" => {
                *variant = "mercyUncapped".into()
            }
            Some(crate::hex_rules::Rule::Interaction { variant }) if variant == "pressure" => {
                *variant = "pressureRatio".into()
            }
            Some(crate::hex_rules::Rule::Fun { variant })
                if matches!(variant.as_str(), "box" | "boxRatio") =>
            {
                *variant = "boxUncapped".into()
            }
            Some(crate::hex_rules::Rule::Fun { variant }) if variant == "round" => {
                *variant = "roundUncapped".into()
            }
            _ => {}
        }
        card.halve_on_high_death_share = card.rule.as_ref()
            .is_some_and(crate::hex_rules::Rule::converts_taken_damage);
        if !crate::hex_rules::normalize_card(&mut card) {
            return Ok(Err(
                "名称、分类或规则超出允许范围。数值上限因转换来源和触发条件而异。",
            ));
        }
        let mut tx = self.room_write().await?;
        let (family, version) = if let Some(id) = &edit.id {
            let existing =
                sqlx::query("SELECT family,version,enabled FROM hex_catalog WHERE id=? AND current=1")
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await?;
            let Some(existing) = existing else {
                return Ok(Err("卡牌版本已变更，请刷新后重试。"));
            };
            let family: String = existing.get("family");
            if catalog_status(&family, Some(existing.get("enabled"))) == "retired" {
                return Ok(Err("这张海克斯已弃用，仅保留历史记录。"));
            }
            (family, existing.get::<i64, _>("version") + 1)
        } else {
            (
                format!("custom_{}", hex::encode(rand::random::<[u8; 8]>())),
                1,
            )
        };
        let active: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM hex_catalog WHERE current=1 AND enabled=1 AND family<>? AND COALESCE(json_extract(body,'$.rule.kind'),'')<>'postGame' AND COALESCE(json_extract(body,'$.rule.variant'),'') NOT IN ('underdog', 'previousHalf', 'noItemsEight', 'noItemsSix', 'lossStreak', 'winStreak', 'bloodSwap')",
        )
        .bind(&family)
        .fetch_one(&mut *tx)
        .await?;
        let counts_toward_pool = edit.enabled && card.unique_key().is_none()
            && !matches!(crate::round_effects::variant(Some(&card)), Some("lossStreak" | "winStreak"));
        if active + i64::from(counts_toward_pool) < 6 {
            return Ok(Err(
                "至少保留6张启用的非唯一海克斯，保证所有人可发牌和刷新。",
            ));
        }
        let before: Option<String> =
            sqlx::query_scalar("SELECT body FROM hex_catalog WHERE family=? AND current=1")
                .bind(&family)
                .fetch_optional(&mut *tx)
                .await?;
        card.id = format!("{family}_r{version}");
        let body = serde_json::to_string(&card).expect("card JSON");
        sqlx::query("UPDATE hex_catalog SET current=0 WHERE family=? AND current=1")
            .bind(&family)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO hex_catalog VALUES(?,?,?,?,?,1,?)")
            .bind(&card.id)
            .bind(&family)
            .bind(version)
            .bind(&body)
            .bind(edit.enabled)
            .bind(now())
            .execute(&mut *tx)
            .await?;
        audit(
            &mut tx,
            actor,
            "card.publish",
            &card.id,
            json!({"before":before.map(decode).transpose()?,"after":card,"enabled":edit.enabled}),
        )
        .await?;
        tx.commit().await?;
        Ok(Ok(body))
    }
    pub(crate) async fn admin_account(
        &self,
        actor: i64,
        user: i64,
        disabled: bool,
    ) -> Result<bool, sqlx::Error> {
        let mut tx = self.room_write().await?;
        // Protect every administrator, including the operator, from accidental lockout.
        let affected = sqlx::query("UPDATE users SET disabled=? WHERE id=? AND is_admin=0")
            .bind(disabled)
            .bind(user)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if affected == 0 {
            return Ok(false);
        };
        if disabled {
            sqlx::query("DELETE FROM sessions WHERE user_id=?")
                .bind(user)
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM collectors WHERE user_id=?")
                .bind(user)
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM collector_pairings WHERE user_id=?")
                .bind(user)
                .execute(&mut *tx)
                .await?;
        }
        audit(
            &mut tx,
            actor,
            "account.status",
            &user.to_string(),
            json!({"disabled":disabled}),
        )
        .await?;
        tx.commit().await?;
        Ok(true)
    }
}
