//! A read-only host login. The access token travels in the run's environment only; the refresh
//! token never leaves the host.
//!
//! The membership login is the Kimi Code managed service's OAuth credential: the provider the
//! `/login` flow writes into `config.toml` carries an `[providers.*.oauth]` table with
//! `storage = "file"` and `key = "oauth/<name>"`, and the tokens live in
//! `credentials/<name>.json` (dir `0700`, files `0600`)
//! (<https://www.kimi.com/code/docs/en/kimi-code-cli/configuration/data-locations.html> and
//! `providers.html`, checked 2027-01-01, and this machine's `~/.kimi-code`). The snapshot is
//! the file's `access_token`, passed to the run through the plan config's `api_key_env` — the
//! documented credential source for a provider (verified on a real `kimi -p` run on this
//! machine, 2027-01-01). The file itself is not copied: the CLI derives the credential file's
//! name from the machine and does not follow the config's oauth key, so the copied file would
//! not be found in a container (verified the same way).
//!
//! The host keeps the only refresh token: a run cannot rotate the host's tokens, and the
//! short-lived access token dies with the container. ASSUMPTION: it lives as long as a run.
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::path::PathBuf;

pub const ENV: &str = "B42_KIMI_LOGIN";

pub fn snapshot() -> Result<String> {
    let home = std::env::var_os("KIMI_CODE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".kimi-code")))
        .context("no Kimi home")?;
    let config = std::fs::read(home.join("config.toml"))
        .context("Kimi plan requires a file-backed Kimi membership login; run kimi /login")?;
    let name = credential_name(&config)?;
    let bytes = std::fs::read(home.join("credentials").join(format!("{name}.json")))
        .with_context(|| format!("cannot read the Kimi login credential {name}.json"))?;
    extract(&bytes)
}

/// The `<name>` of the file-backed OAuth credential the managed provider names, from its
/// `key = "oauth/<name>"`. Exactly one such provider: none means an API-key-only login, more
/// than one is ambiguous; both fail before a container starts.
fn credential_name(config: &[u8]) -> Result<String> {
    let text = std::str::from_utf8(config).context("invalid Kimi config.toml")?;
    let config: toml::Value = toml::from_str(text).context("invalid Kimi config.toml")?;
    let Some(providers) = config.get("providers").and_then(toml::Value::as_table) else {
        anyhow::bail!("Kimi plan requires a Kimi membership login; run kimi /login");
    };
    let mut names = providers.values().filter_map(|p| {
        let oauth = p.get("oauth")?;
        let name = oauth.get("key")?.as_str()?.strip_prefix("oauth/")?;
        (oauth.get("storage")?.as_str()? == "file").then(|| name.to_owned())
    });
    let name = names
        .next()
        .context("Kimi plan requires a Kimi membership login; run kimi /login")?;
    ensure!(
        names.next().is_none(),
        "Kimi plan found more than one file-backed Kimi login; log out the others"
    );
    Ok(name)
}

/// The access token of a file-backed OAuth login. A credential without a refresh token is not
/// the membership login (it cannot be kept alive on the host).
fn extract(bytes: &[u8]) -> Result<String> {
    let auth: Value =
        serde_json::from_slice(bytes).map_err(|_| anyhow::anyhow!("invalid Kimi login file"))?;
    ensure!(
        ["access_token", "refresh_token"]
            .iter()
            .all(|key| auth[key].as_str().is_some_and(|s| !s.trim().is_empty())),
        "Kimi plan requires a Kimi membership login; run kimi /login"
    );
    Ok(auth["access_token"].as_str().unwrap().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"
default_model = "kimi-code/kimi-for-coding"

[providers."managed:kimi-code"]
type = "kimi"
base_url = "https://api.kimi.ai/coding/v1"

[providers."managed:kimi-code".oauth]
storage = "file"
key = "oauth/kimi-code-env-abc"
oauth_host = "https://auth.kimi.ai"

[models."kimi-code/kimi-for-coding"]
provider = "managed:kimi-code"
model = "kimi-for-coding"
"#;

    #[test]
    fn the_credential_name_comes_from_the_managed_providers_oauth_key() {
        assert_eq!(
            credential_name(CONFIG.as_bytes()).unwrap(),
            "kimi-code-env-abc"
        );
    }

    #[test]
    fn no_oauth_provider_means_an_api_key_only_login() {
        let no_provider = "[providers.moonshot]\ntype = \"kimi\"\n";
        let no_oauth = "[providers.moonshot]\ntype = \"kimi\"\n[providers.moonshot.oauth]\nstorage = \"memory\"\nkey = \"oauth/x\"\n";
        for config in [no_provider, no_oauth] {
            assert!(credential_name(config.as_bytes()).is_err(), "{config}");
        }
    }

    #[test]
    fn two_file_backed_logins_are_ambiguous() {
        let two = "[providers.a.oauth]\nstorage = \"file\"\nkey = \"oauth/a\"\n[providers.b.oauth]\nstorage = \"file\"\nkey = \"oauth/b\"\n";
        assert!(credential_name(two.as_bytes()).is_err());
    }

    #[test]
    fn the_snapshot_is_the_access_token_and_excludes_everything_else() {
        let raw = br#"{"access_token":"access-secret","refresh_token":"host-only","expires_at":123,"scope":"all"}"#;
        assert_eq!(extract(raw).unwrap(), "access-secret");
        // No access token, or none of it a membership login (no refresh token): refused.
        assert!(extract(br#"{"refresh_token":"host-only"}"#).is_err());
        assert!(extract(br#"{"access_token":"a"}"#).is_err());
        assert!(extract(br#"{"access_token":" ","refresh_token":"r"}"#).is_err());
        assert!(extract(b"not json").is_err());
    }
}
