mod api;
mod collector;
mod draft;
mod history;
mod matches;
mod settlement;
mod simulation;
mod store;
#[cfg(test)]
mod tests;

use std::{env, path::PathBuf};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let database = env::var_os("ROOM_WEB_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data/rooms.sqlite"));
    let store = store::Store::open(&database).await?;
    tokio::spawn(draft::settle_on_deadline(store.clone()));
    let secure_cookie = env::var("ROOM_WEB_SECURE_COOKIE").as_deref() == Ok("1");
    let host = env::var("ROOM_WEB_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port = env::var("ROOM_WEB_PORT")
        .unwrap_or_else(|_| "8787".to_owned())
        .parse()?;
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    let address = listener.local_addr()?;
    let simulation_enabled = cfg!(debug_assertions) && address.ip().is_loopback() && !secure_cookie;
    println!("同桌 API  http://{address}");
    axum::serve(listener, api::router(store, secure_cookie, simulation_enabled)).await?;
    Ok(())
}
