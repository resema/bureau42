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
    /// The `[agent]` table of the same file (#189). `b42-agents` reads and checks it.
    #[serde(rename = "agent")]
    _agent: Option<toml::Table>,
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
    let Some(file) = FILE.get() else {
        return Ok(None);
    };
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", file.display())),
    };
    usage_limit_in(&text).with_context(|| format!("invalid settings in {}", file.display()))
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
