mod admin;
mod analytics;
mod adventure;
mod api;
mod city;
mod collector;
mod collector_coordination;
mod desktop_updates;
mod game_accounts;
mod draft;
mod hex_interactions;
mod hex_rules;
#[cfg(test)]
mod hex_rules_tests;
mod history;
mod friends;
mod matches;
mod round_effects;
mod room_invites;
mod match_review;
mod new_hex;
mod post_game;
mod repair;
mod security;
mod settlement;
mod simulation;
mod store;
#[cfg(test)]
mod tests;

use std::{env, path::PathBuf};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if env::args().nth(1).as_deref() == Some("--check-smtp") {
        return api::check_smtp().await;
    }
    let database = env::var_os("ROOM_WEB_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data/rooms.sqlite"));
    let store = store::Store::open(&database).await?;
    let args: Vec<_> = env::args().collect();
    if args
        .get(1)
        .is_some_and(|a| a == "--preview-missing-settlement" || a == "--repair-missing-settlement")
    {
        let room = args
            .get(2)
            .ok_or("Specify room code, platform and game id")?;
        let platform = args.get(3).ok_or("Specify platform and game id")?;
        let game = args.get(4).ok_or("Specify game id")?;
        let result = repair::missing_settlement(
            &store,
            room,
            platform,
            game,
            args[1] == "--repair-missing-settlement",
        )
        .await?;
        println!("{}", serde_json::to_string_pretty(&result)?);
        return Ok(());
    }
    if args.get(1).is_some_and(|a| a == "--grant-admin") {
        let username = args.get(2).ok_or("请指定已注册的登录账号名")?;
        if !store.bootstrap_super_admin(username).await? {
            return Err(
                "超级管理员已初始化或账号不存在；后续权限只能由超级管理员在后台分配".into(),
            );
        }
        println!("已设置唯一超级管理员，后续请在后台分配权限。");
        return Ok(());
    }
    tokio::spawn(draft::settle_on_deadline(store.clone()));
    let secure_cookie = env::var("ROOM_WEB_SECURE_COOKIE").as_deref() == Ok("1");
    let config = security::Config {
        origin: env::var("ROOM_WEB_PUBLIC_ORIGIN")
            .ok()
            .filter(|v| !v.is_empty()),
        trust_proxy: env::var("ROOM_WEB_TRUST_PROXY").as_deref() == Ok("1"),
    };
    if config
        .origin
        .as_deref()
        .is_some_and(|o| !security::valid_origin(o))
    {
        return Err("ROOM_WEB_PUBLIC_ORIGIN 必须是完整 HTTPS 域名，不能含路径或末尾斜杠".into());
    }
    if secure_cookie && config.origin.is_none() {
        return Err("安全 Cookie 模式需要设置 ROOM_WEB_PUBLIC_ORIGIN".into());
    }
    let host = env::var("ROOM_WEB_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port = env::var("ROOM_WEB_PORT")
        .unwrap_or_else(|_| "8787".to_owned())
        .parse()?;
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    let address = listener.local_addr()?;
    let simulation_enabled = cfg!(debug_assertions) && address.ip().is_loopback() && !secure_cookie;
    println!("同桌 API  http://{address}");
    store.prune_matches(history::cutoff()).await.map_err(|e| format!("Match cleanup failed: {e:?}"))?;
    let cleanup = store.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            if let Err(err) = cleanup.prune_matches(history::cutoff()).await {
                eprintln!("Match cleanup failed: {err:?}");
            }
        }
    });
    axum::serve(
        listener,
        api::router_with_release(store, secure_cookie, simulation_enabled, config,
            env::var_os("ROOM_WEB_DESKTOP_RELEASE")
                .filter(|path| !path.is_empty())
                .map(|path| desktop_updates::DesktopRelease::read(std::path::Path::new(&path)))
                .transpose()?)
            .into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await?;
    Ok(())
}
