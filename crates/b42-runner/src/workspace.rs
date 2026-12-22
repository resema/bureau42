//! Host-side workspace: a depth-1 clone, so a seeded bug cannot be found in history.

use anyhow::{Context, Result, bail};
use std::path::Path;
use std::process::Command;

pub fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .context("cannot run git")?;
    if !out.status.success() {
        bail!(
            "git {} failed: {}",
            args.first().unwrap_or(&""),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Clone `base` of `remote_url` into `dest` with depth 1, no tags, single branch.
/// Returns the base sha. A local remote needs a `file://` URL, or git ignores the depth.
pub fn prepare(remote_url: &str, base: &str, dest: &Path) -> Result<String> {
    let out = Command::new("git")
        .args([
            "clone",
            "--depth",
            "1",
            "--no-tags",
            "--single-branch",
            "--branch",
            base,
        ])
        .arg(remote_url)
        .arg(dest)
        .output()
        .context("cannot run git")?;
    if !out.status.success() {
        bail!(
            "git clone failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    git(dest, &["rev-parse", "HEAD"])
}
