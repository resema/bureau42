//! `b42 pause` and `b42 resume` (arc42 05 "Pause and resume").

use anyhow::Result;
use b42_store::pause;

/// How a change from these commands is recorded.
const VIA: &str = "cli";

/// The login name on the host, `unknown` if the environment names none.
fn login() -> String {
    ["USER", "LOGNAME"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|name| !name.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

pub async fn pause_command(note: Option<&str>) -> Result<i32> {
    let pool = b42_store::connect_from_env().await?;
    let paused = pause::pause(&pool, &login(), VIA, note).await?;
    println!("{}", paused.text());
    Ok(0)
}

pub async fn resume_command() -> Result<i32> {
    let pool = b42_store::connect_from_env().await?;
    match pause::resume(&pool, &login(), VIA).await? {
        Some(ended) => println!("resumed; bureau42 was paused since {}", ended.since),
        None => println!("bureau42 is not paused"),
    }
    Ok(0)
}
