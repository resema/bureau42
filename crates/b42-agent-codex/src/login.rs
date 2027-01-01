//! A read-only host login. Only the container's private memory holds its copy.
use anyhow::{Context, Result, ensure};
use b42_agent::{HomeFile, Launch};
use serde_json::{Value, json};
use std::path::PathBuf;

pub const ENV: &str = "B42_CODEX_LOGIN";

pub fn snapshot() -> Result<String> {
    let home = std::env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".codex")))
        .context("no Codex home")?;
    let bytes = std::fs::read(home.join("auth.json"))
        .context("Codex plan requires a file-backed ChatGPT login; run codex login")?;
    extract(&bytes)
}

fn extract(bytes: &[u8]) -> Result<String> {
    let auth: Value =
        serde_json::from_slice(bytes).map_err(|_| anyhow::anyhow!("invalid Codex login file"))?;
    let tokens = &auth["tokens"];
    ensure!(
        auth["auth_mode"] == "chatgpt"
            && ["access_token", "id_token"]
                .iter()
                .all(|key| tokens[key].as_str().is_some_and(|s| !s.trim().is_empty())),
        "Codex plan requires ChatGPT login; run codex login"
    );
    Ok(json!({
        "auth_mode":"chatgpt",
        "last_refresh":auth["last_refresh"],
        "tokens":{"access_token": tokens["access_token"], "id_token":tokens["id_token"],
                  "account_id":tokens["account_id"], "refresh_token":""}
    })
    .to_string())
}

pub fn forms(login: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(login) else {
        return vec![];
    };
    ["access_token", "id_token"]
        .into_iter()
        .filter_map(|k| v["tokens"][k].as_str().map(str::to_owned))
        .collect()
}

pub fn prepare(launch: &mut Launch) {
    launch.files[0].content.insert_str(
        0,
        "forced_login_method = \"chatgpt\"\ncli_auth_credentials_store = \"file\"\n",
    );
    launch.files.push(HomeFile {
        rel: ".codex/plan.sh".into(),
        executable: true,
        content: r#"#!/bin/sh
set -eu
umask 077
CODEX_HOME=$(mktemp -d /dev/shm/b42.XXXXXXXX)
export CODEX_HOME
cp "$HOME/.codex/config.toml" "$CODEX_HOME/config.toml"
printf '%s' "$B42_CODEX_LOGIN" > "$CODEX_HOME/auth.json"
unset B42_CODEX_LOGIN CODEX_API_KEY OPENAI_API_KEY
exec "$@"
"#
        .into(),
    });
    launch.command.splice(
        0..0,
        [
            "sh".into(),
            format!("{}/.codex/plan.sh", b42_agent::AGENT_HOME),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshot_excludes_refresh_key_and_other_host_state() {
        let raw=br#"{"auth_mode":"chatgpt","OPENAI_API_KEY":"secret","tokens":{"refresh_token":"secret","id_token":"id","access_token":"access","account_id":"acct"}}"#;
        let login = extract(raw).unwrap();
        assert!(!login.contains("secret"));
        assert_eq!(forms(&login), ["access", "id"]);
        assert!(extract(br#"{"auth_mode":"apikey","OPENAI_API_KEY":"secret"}"#).is_err());
    }
}
