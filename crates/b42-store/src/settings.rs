//! The owner's settings of this host: `~/.config/bureau42/config.toml`, or the file named in
//! [`FILE_ENV`]. It is read again at each use, so a change counts at once, without a restart or
//! a deploy. No file, or a setting left out: the default.
//!
//! Only a program that called [`enable`] reads it, so that no test depends on the host's file.

use crate::budget::Price;
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Environment variable with the path of the settings file.
pub const FILE_ENV: &str = "B42_CONFIG";

/// The repository (name or `owner/name`) that is bureau42's own; default none.
pub const SELF_REPO_ENV: &str = "B42_SELF_REPO";
/// The `cargo` that builds a release, when the daemon's `PATH` has none.
pub const CARGO_ENV: &str = "B42_CARGO";
/// The container of the database, for `pg_dump` and `pg_restore`.
pub const CONTAINER_ENV: &str = "B42_DB_CONTAINER";

static FILE: OnceLock<PathBuf> = OnceLock::new();

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    /// From how many percent of the plan window on new runs wait (SYS-38).
    usage_limit_percent: Option<f64>,
    /// The token budget of one step run; `B42_STEP_BUDGET_TOKENS` wins.
    step_budget_tokens: Option<u64>,
    /// Hosts that step containers may reach besides the built-in ones (SYS-101).
    #[serde(default)]
    allowed_hosts: Vec<String>,
    /// The `[agent]` table of the same file (#189). `b42-agents` reads and checks it.
    #[serde(rename = "agent")]
    _agent: Option<toml::Table>,
    /// The `[deploy]` table (#243).
    #[serde(default)]
    deploy: DeploySettings,
    /// Dollars the Codex runs may cost in a calendar month (#190).
    codex_monthly_budget_usd: Option<f64>,
    /// Dollars the Codex runs may cost in a calendar day (#190).
    codex_daily_budget_usd: Option<f64>,
    /// The prices of the Codex models, by name (#190).
    #[serde(default)]
    codex_price: BTreeMap<String, Price>,
    /// Dollars the Kimi runs may cost in a calendar month (F367).
    kimi_monthly_budget_usd: Option<f64>,
    /// Dollars the Kimi runs may cost in a calendar day (F367).
    kimi_daily_budget_usd: Option<f64>,
    /// The prices of the Kimi models, by name (F367).
    #[serde(default)]
    kimi_price: BTreeMap<String, Price>,
}

/// The billed budgets and prices of one agent, from its keys of the file
/// (`{agent}_monthly_budget_usd` and so on, #190, F367); a budget `None`: not set.
#[derive(Debug, Default)]
pub(crate) struct BilledSettings {
    pub monthly_budget_usd: Option<f64>,
    pub daily_budget_usd: Option<f64>,
    pub prices: BTreeMap<String, Price>,
}

/// What `b42 deploy` and the daemon's deploy offer take from the file when the environment
/// variable is not set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeploySettings {
    /// The registered repository that is bureau42 itself.
    pub self_repo: Option<String>,
    /// The `cargo` that builds a release.
    pub cargo: Option<String>,
    /// The container of the database.
    pub container: Option<String>,
}

impl DeploySettings {
    /// The rule of `b42 deploy` and of the deploy offer: an environment variable that is set
    /// and not empty wins over the file.
    pub fn with_env(self, var: impl Fn(&str) -> Option<String>) -> DeploySettings {
        let set = |v: Option<String>| v.filter(|v| !v.is_empty());
        let pick = |env, file| set(var(env)).or_else(|| set(file));
        DeploySettings {
            self_repo: pick(SELF_REPO_ENV, self.self_repo),
            cargo: pick(CARGO_ENV, self.cargo),
            container: pick(CONTAINER_ENV, self.container),
        }
    }
}

/// Read the settings from now on; `b42` and `b42d` call it when they start. `b42-agents` finds
/// its `[agent]` table by the same rule for the path: change both together.
pub fn enable() {
    let set = |v: &str| std::env::var_os(v).filter(|p| !p.is_empty());
    let file = set(FILE_ENV)
        .map(PathBuf::from)
        .or_else(|| set("HOME").map(|h| PathBuf::from(h).join(".config/bureau42/config.toml")));
    if let Some(file) = file {
        enable_file(file);
    }
}

/// [`enable`] with the file given; the first call counts.
pub fn enable_file(file: PathBuf) {
    let _ = FILE.set(file);
}

/// The share of the plan window at which new runs wait, 0.01 to 1.0; `None`: not set. A file
/// that is not valid is an error, not a silent default.
pub fn usage_limit() -> Result<Option<f64>> {
    read(usage_limit_in)
}

/// The token budget of one step run; `None`: not set (the runner's default holds).
pub fn step_budget_tokens() -> Result<Option<u64>> {
    read(step_budget_tokens_in)
}

/// The `[deploy]` table; all `None`: not set.
pub fn deploy() -> Result<DeploySettings> {
    read(deploy_in)
}

/// What `parse` finds in the file; without a file, the default.
fn read<T: Default>(parse: impl FnOnce(&str) -> Result<T>) -> Result<T> {
    let Some(file) = FILE.get() else {
        return Ok(T::default());
    };
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", file.display())),
    };
    parse(&text).with_context(|| format!("invalid settings in {}", file.display()))
}

/// The billed budgets and prices of the agent `agent`, from its keys of the file
/// (`{agent}_monthly_budget_usd` and so on, #190, F367); a budget `None`: not set. Any billed
/// agent reads its own keys here: adding a CLI names no store code (F230).
pub(crate) fn billed(agent: &str) -> Result<BilledSettings> {
    read(|text| billed_in(text, agent))
}

/// [`billed`] of a parsed file; the figures validate as the typed readers validate theirs.
fn billed_in(text: &str, agent: &str) -> Result<BilledSettings> {
    let file = toml::from_str::<toml::Table>(text)?;
    let valid = |key: &str, v: f64| {
        anyhow::ensure!(
            v.is_finite() && v >= 0.0,
            "{key} must be 0 or more, got {v}"
        );
        Ok(())
    };
    let figure = |part: &str| -> Result<Option<f64>> {
        let name = format!("{agent}_{part}");
        let Some(v) = file.get(&name) else {
            return Ok(None);
        };
        let v = match v {
            toml::Value::Float(f) => *f,
            toml::Value::Integer(i) => *i as f64,
            _ => anyhow::bail!("{name} must be a number, got {v}"),
        };
        valid(&name, v)?;
        Ok(Some(v))
    };
    let name = format!("{agent}_price");
    let mut prices = BTreeMap::new();
    if let Some(v) = file.get(&name) {
        let toml::Value::Table(models) = v else {
            anyhow::bail!("{name} must be a table, got {v}");
        };
        for (model, v) in models {
            let price: Price = v
                .clone()
                .try_into()
                .with_context(|| format!("{name}.{model:?} is not a price"))?;
            for (field, x) in [
                ("input", price.input),
                ("cached_input", price.cached_input),
                ("output", price.output),
            ] {
                valid(&format!("{name}.{model:?}.{field}"), x)?;
            }
            prices.insert(model.clone(), price);
        }
    }
    // A key of this agent that no reader takes (a `{agent}_weekly_budget_usd`, a typo) is
    // an error, not a setting that silently does nothing (#190's strictness, per agent).
    let known = [
        format!("{agent}_monthly_budget_usd"),
        format!("{agent}_daily_budget_usd"),
        name.clone(),
    ];
    for key in file.keys() {
        if key.starts_with(&format!("{agent}_")) && !known.contains(key) {
            anyhow::bail!("{key} is not a key bureau42 reads");
        }
    }
    Ok(BilledSettings {
        monthly_budget_usd: figure("monthly_budget_usd")?,
        daily_budget_usd: figure("daily_budget_usd")?,
        prices,
    })
}

/// The Codex budgets and prices.
pub(crate) fn codex() -> Result<BilledSettings> {
    billed("codex")
}

/// The whole file, as every reader takes it: an invalid figure stops each of them.
fn settings_in(text: &str) -> Result<Settings> {
    let settings = toml::from_str::<Settings>(text)?;
    let valid = |key: &str, v: f64| {
        anyhow::ensure!(
            v.is_finite() && v >= 0.0,
            "{key} must be 0 or more, got {v}"
        );
        Ok(())
    };
    for (agent, monthly, daily, prices) in [
        (
            "codex",
            &settings.codex_monthly_budget_usd,
            &settings.codex_daily_budget_usd,
            &settings.codex_price,
        ),
        (
            "kimi",
            &settings.kimi_monthly_budget_usd,
            &settings.kimi_daily_budget_usd,
            &settings.kimi_price,
        ),
    ] {
        if let Some(usd) = monthly {
            valid(&format!("{agent}_monthly_budget_usd"), *usd)?;
        }
        if let Some(usd) = daily {
            valid(&format!("{agent}_daily_budget_usd"), *usd)?;
        }
        for (model, price) in prices {
            for (field, v) in [
                ("input", price.input),
                ("cached_input", price.cached_input),
                ("output", price.output),
            ] {
                valid(&format!("{agent}_price.{model:?}.{field}"), v)?;
            }
        }
    }
    Ok(settings)
}

fn step_budget_tokens_in(text: &str) -> Result<Option<u64>> {
    let budget = settings_in(text)?.step_budget_tokens;
    anyhow::ensure!(budget != Some(0), "step_budget_tokens must be more than 0");
    Ok(budget)
}

fn deploy_in(text: &str) -> Result<DeploySettings> {
    Ok(settings_in(text)?.deploy)
}

fn usage_limit_in(text: &str) -> Result<Option<f64>> {
    let Some(pct) = settings_in(text)?.usage_limit_percent else {
        return Ok(None);
    };
    anyhow::ensure!(
        (1.0..=100.0).contains(&pct),
        "usage_limit_percent must be from 1 to 100, got {pct}"
    );
    Ok(Some(pct / 100.0))
}

/// The owner's exact host names that step containers may reach besides the built-in ones; empty:
/// no file or no entry. An invalid entry or file is an error.
pub fn allowed_hosts() -> Result<Vec<String>> {
    read(allowed_hosts_in)
}

fn allowed_hosts_in(text: &str) -> Result<Vec<String>> {
    let hosts = settings_in(text)?.allowed_hosts;
    for host in &hosts {
        anyhow::ensure!(
            is_host_name(host),
            "allowed_hosts takes exact host names only (no wildcard, scheme, port, path or IP \
             address), got {host:?}"
        );
    }
    Ok(hosts)
}

/// Labels of 1 to 63 letters, digits and inner hyphens, 253 characters in all. A last label that
/// is a number makes an IPv4 address in one of its spellings (`127.1`, `0x7f000001`).
fn is_host_name(host: &str) -> bool {
    let label = |l: &str| {
        (1..=63).contains(&l.len())
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !l.starts_with('-')
            && !l.ends_with('-')
    };
    let number = |l: &str| match l.strip_prefix("0x").or_else(|| l.strip_prefix("0X")) {
        Some(hex) => hex.bytes().all(|b| b.is_ascii_hexdigit()),
        None => l.bytes().all(|b| b.is_ascii_digit()),
    };
    host.len() <= 253 && host.split('.').all(label) && !host.rsplit('.').next().is_some_and(number)
}

/// Host-selected credential and fallback guard for one CLI.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "auth", rename_all = "snake_case", deny_unknown_fields)]
pub enum Login {
    ApiKey {},
    Plan {
        runs: std::num::NonZeroU32,
        hours: std::num::NonZeroU32,
    },
}

pub fn logins() -> Result<BTreeMap<String, Login>> {
    read(|text| {
        let Some(agent) = settings_in(text)?._agent else {
            return Ok(BTreeMap::new());
        };
        Ok(agent
            .get("login")
            .cloned()
            .map(toml::Value::try_into)
            .transpose()?
            .unwrap_or_default())
    })
}

/// Agents with explicit price or budget settings, even before their first run.
pub fn budget_agents() -> Result<std::collections::BTreeSet<String>> {
    read(|text| {
        settings_in(text)?;
        let table = toml::from_str::<toml::Table>(text)?;
        Ok(table
            .keys()
            .filter_map(|key| {
                ["_daily_budget_usd", "_monthly_budget_usd", "_price"]
                    .iter()
                    .find_map(|suffix| key.strip_suffix(suffix).map(str::to_owned))
            })
            .collect())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sys38_the_limit_is_read_and_nonsense_refused() {
        assert_eq!(usage_limit_in("").unwrap(), None);
        assert_eq!(usage_limit_in("# only a comment").unwrap(), None);
        assert_eq!(
            usage_limit_in("usage_limit_percent = 95").unwrap(),
            Some(0.95)
        );
        assert_eq!(
            usage_limit_in("usage_limit_percent = 100").unwrap(),
            Some(1.0)
        );
        for bad in [
            "usage_limit_percent = 0",
            "usage_limit_percent = 101",
            "usage_limit_percent = nan",
            "usage_limit_percent = \"95\"",
            "usage_limit = 95",
            "nonsense",
        ] {
            assert!(usage_limit_in(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_step_budget_is_read_and_nonsense_refused() {
        assert_eq!(step_budget_tokens_in("").unwrap(), None);
        assert_eq!(
            step_budget_tokens_in("step_budget_tokens = 8000000").unwrap(),
            Some(8_000_000)
        );
        for bad in [
            "step_budget_tokens = 0",
            "step_budget_tokens = -1",
            "step_budget_tokens = 1.5",
            "step_budget_tokens = \"8000000\"",
        ] {
            assert!(step_budget_tokens_in(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn sys64_bug243_the_deploy_table_is_read_and_an_unknown_key_refused() {
        assert_eq!(deploy_in("").unwrap(), DeploySettings::default());
        let text = "usage_limit_percent = 95\n[deploy]\nself_repo = \"o/r\"\n\
                    cargo = \"/opt/cargo\"\ncontainer = \"db\"";
        assert_eq!(
            deploy_in(text).unwrap(),
            DeploySettings {
                self_repo: Some("o/r".into()),
                cargo: Some("/opt/cargo".into()),
                container: Some("db".into()),
            }
        );
        assert_eq!(usage_limit_in(text).unwrap(), Some(0.95));
        for bad in [
            "[deploy]\nrepo = \"o/r\"",
            "[deploy]\ncargo = 1",
            "deploy = \"o/r\"",
        ] {
            assert!(deploy_in(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn sys64_bug243_the_environment_wins_over_the_settings_file() {
        let file = DeploySettings {
            self_repo: Some("file/repo".into()),
            cargo: Some("/file/cargo".into()),
            container: Some(String::new()),
        };
        let unset = DeploySettings {
            container: None,
            ..file.clone()
        };
        assert_eq!(file.clone().with_env(|_| None), unset);
        assert_eq!(file.clone().with_env(|_| Some(String::new())), unset);
        let env = |k: &str| (k != CARGO_ENV).then(|| format!("env-{k}"));
        assert_eq!(
            file.with_env(env),
            DeploySettings {
                self_repo: Some(format!("env-{SELF_REPO_ENV}")),
                cargo: Some("/file/cargo".into()),
                container: Some(format!("env-{CONTAINER_ENV}")),
            }
        );
    }
}
