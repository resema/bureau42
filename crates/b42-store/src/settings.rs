//! The owner's settings of this host: `~/.config/bureau42/config.toml`, or the file named in
//! [`FILE_ENV`]. It is read again at each use, so a change counts at once, without a restart or
//! a deploy. No file, or a setting left out: the default.
//!
//! Only a program that called [`enable`] reads it, so that no test depends on the host's file.

use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Environment variable with the path of the settings file.
pub const FILE_ENV: &str = "B42_CONFIG";

static FILE: OnceLock<PathBuf> = OnceLock::new();

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    /// From how many percent of the plan window on new runs wait (SYS-38).
    usage_limit_percent: Option<f64>,
    /// Hosts that step containers may reach besides the built-in ones (SYS-101).
    #[serde(default)]
    allowed_hosts: Vec<String>,
    /// `b42-agents` reads this table from the same file; it is only accepted here.
    #[serde(rename = "agent")]
    _agent: Option<toml::Table>,
}

/// Read the settings from now on; `b42` and `b42d` call it when they start.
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
    Ok(read(usage_limit_in)?.flatten())
}

/// What `parse` makes of the settings file as it is now; `None`: no file.
fn read<T>(parse: impl FnOnce(&str) -> Result<T>) -> Result<Option<T>> {
    let Some(file) = FILE.get() else {
        return Ok(None);
    };
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", file.display())),
    };
    parse(&text)
        .map(Some)
        .with_context(|| format!("invalid settings in {}", file.display()))
}

fn usage_limit_in(text: &str) -> Result<Option<f64>> {
    let Some(pct) = toml::from_str::<Settings>(text)?.usage_limit_percent else {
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
    Ok(read(allowed_hosts_in)?.unwrap_or_default())
}

fn allowed_hosts_in(text: &str) -> Result<Vec<String>> {
    let hosts = toml::from_str::<Settings>(text)?.allowed_hosts;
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
}
