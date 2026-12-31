use super::*;
use crate::{adventure::Event, city::City, draft::Card};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
type Reply = ApiResult<Json<Value>>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RoomCode {
    room_code: String,
}
#[derive(Deserialize)]
pub(super) struct Choice {
    enabled: bool,
    probability: Option<u8>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Rules {
    room_code: String,
    blocked: HashSet<String>,
    cities: HashMap<String, Choice>,
}
fn bad(message: &'static str) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, message)
}
pub(super) async fn load(
    State(app): State<App>,
    headers: HeaderMap,
    Query(q): Query<RoomCode>,
) -> Reply {
    let id = require_user(&app, &headers).await?.id;
    let mut tx = app.store.0.begin().await.map_err(StoreError::from)?;
    let room = store::find_owned_room(&mut tx, id, &q.room_code).await?;
    let rows:Vec<(String,String,String,bool)>=sqlx::query_as("SELECT family,json_extract(body,'$.name'),json_extract(body,'$.category'),family NOT IN(SELECT family FROM room_card_blocks WHERE room_id=?) FROM hex_catalog WHERE current=1 AND enabled=1 ORDER BY 3,2")
 .bind(room.id).fetch_all(&mut *tx).await.map_err(StoreError::from)?;
    let mut cards:Vec<_>=rows.into_iter().map(|(id,name,category,enabled)|json!({ "id":id,"name":name,"category":category,"enabled":enabled })).collect();
    let hunt: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT 1 FROM room_card_blocks WHERE room_id=? AND family='rebel_hunt')",
    )
    .bind(room.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(StoreError::from)?;
    if !cards.iter().any(|c| c["id"] == "rebel_hunt") {
        cards.push(json!({"id":"rebel_hunt","name":"讨伐反贼","category":"趣味","enabled":hunt}));
    }
    let rows:Vec<(String,u8,bool,Option<u8>)>=sqlx::query_as("SELECT s.id,s.probability,COALESCE(r.enabled,1),r.probability FROM city_settings s LEFT JOIN room_city_rules r ON r.city=s.id AND r.room_id=? WHERE s.enabled=1 ORDER BY s.id")
 .bind(room.id).fetch_all(&mut *tx).await.map_err(StoreError::from)?;
    let cities:Vec<_>=rows.into_iter().map(|(id,base,enabled,custom)|json!({"id":id,"enabled":enabled,"base":base,"probability":custom.unwrap_or(base)})).collect();
    Ok(Json(json!({"cards":cards,"cities":cities})))
}

pub(super) async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    body: Result<Json<Rules>, JsonRejection>,
) -> Reply {
    let rules = json_body(body)?;
    let id = require_user(&app, &headers).await?.id;
    let mut tx = app.store.room_write().await.map_err(StoreError::from)?;
    let room = store::find_owned_room(&mut tx, id, &rules.room_code).await?;
    let catalog: Vec<(String, String)> =
        sqlx::query_as("SELECT family,body FROM hex_catalog WHERE current=1 AND enabled=1")
            .fetch_all(&mut *tx)
            .await
            .map_err(StoreError::from)?;
    if rules
        .blocked
        .iter()
        .any(|key| key != "rebel_hunt" && !catalog.iter().any(|(k, _)| k == key))
    {
        return Err(bad("牌库已更新，请重新打开房间设置。"));
    }
    let cards: Vec<Card> = catalog
        .iter()
        .filter(|(key, _)| !rules.blocked.contains(key))
        .map(|(_, b)| serde_json::from_str(b).map_err(|_| ApiError::internal()))
        .collect::<Result<_, _>>()?;
    let cities: Vec<(String, u8)> =
        sqlx::query_as("SELECT id,probability FROM city_settings WHERE enabled=1")
            .fetch_all(&mut *tx)
            .await
            .map_err(StoreError::from)?;
    if rules
        .cities
        .keys()
        .any(|key| !cities.iter().any(|(k, _)| k == key))
    {
        return Err(bad("城邦已更新，请重新打开房间设置。"));
    }
    // Linked stories do not occupy any of the random draw's 100 outcomes.
    let mut total = 0u32;
    let mut checks = vec![None];
    for (key, base) in &cities {
        let choice = rules.cities.get(key);
        if choice.is_some_and(|v| !v.enabled) {
            continue;
        }
        if key != "rebellion" {
            let p = choice.and_then(|c| c.probability).unwrap_or(*base);
            total += u32::from(p);
            if p == 0 {
                continue;
            }
        }
        if let Some(c) = match key.as_str() {
            "littleK" => Some(City::LittleK),
            "dormVsSolo" => Some(City::Isolated(1, 5)),
            "chaos" => Some(City::Chaos),
            "totalMadness" => Some(City::TotalMadness),
            "heartsteel" => Some(City::Heartsteel),
            "quickRefine" => Some(City::QuickRefineStreak),
            _ => Event::parse(key).map(City::Adventure),
        } {
            checks.push(Some(c));
        }
    }
    if total > 100 {
        return Err(bad("已启用城邦的概率合计不能超过 100%。"));
    }
    if !rules.blocked.is_empty() {
        for city in checks {
            let usable = cards
                .iter()
                .filter(|c| c.unique_key().is_none() && city.is_none_or(|s| s.allows_card(c)));
            if usable
                .clone()
                .filter(|c| {
                    c.category == "增伤"
                        && !matches!(
                            crate::round_effects::variant(Some(c)),
                            Some("lossStreak" | "winStreak")
                        )
                })
                .count()
                < 6
                || !usable.clone().any(|c| {
                    c.category == "趣味"
                        && !matches!(
                            crate::adventure::variant(c),
                            Some(
                                "loveHate"
                                    | "usurp"
                                    | "eradicate"
                                    | "amnesty"
                                    | "consorts"
                                    | "regent"
                            )
                        )
                })
            {
                return Err(bad(
                    "牌池不足，每种可触发的城邦至少需保留 6 张常规增伤和 1 张非唯一常规趣味牌。",
                ));
            }
        }
    }
    sqlx::query("DELETE FROM room_card_blocks WHERE room_id=?")
        .bind(room.id)
        .execute(&mut *tx)
        .await
        .map_err(StoreError::from)?;
    sqlx::query("DELETE FROM room_city_rules WHERE room_id=?")
        .bind(room.id)
        .execute(&mut *tx)
        .await
        .map_err(StoreError::from)?;
    for key in rules.blocked {
        sqlx::query("INSERT INTO room_card_blocks(room_id,family) VALUES(?,?)")
            .bind(room.id)
            .bind(key)
            .execute(&mut *tx)
            .await
            .map_err(StoreError::from)?;
    }
    for (key, choice) in rules.cities {
        if choice.probability.is_some_and(|p| p > 100)
            || key == "rebellion" && choice.probability.is_some()
        {
            return Err(bad("请检查城邦概率，联动城邦不可设置概率。"));
        }
        sqlx::query(
            "INSERT INTO room_city_rules(room_id,city,enabled,probability) VALUES(?,?,?,?)",
        )
        .bind(room.id)
        .bind(key)
        .bind(choice.enabled)
        .bind(choice.probability)
        .execute(&mut *tx)
        .await
        .map_err(StoreError::from)?;
    }
    tx.commit().await.map_err(StoreError::from)?;
    Ok(Json(json!({"ok":true})))
}
