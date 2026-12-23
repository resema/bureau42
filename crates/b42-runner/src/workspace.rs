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

/// `git -c` options that make git ask `gh auth git-credential`.
pub const GH_CREDENTIALS: [&str; 4] = [
    "-c",
    "credential.helper=",
    "-c",
    "credential.helper=!gh auth git-credential",
];

/// Clone `base` of `remote_url` into `dest` with depth 1, no tags, single branch.
/// Returns the base sha. A local remote needs a `file://` URL, or git ignores the depth.
pub fn prepare(remote_url: &str, base: &str, dest: &Path) -> Result<String> {
    let mut cmd = Command::new("git");
    // A private GitHub repository: let `gh` answer for the credentials, with
    // no change to any git config.
    if remote_url.starts_with("https://github.com/") {
        cmd.args(GH_CREDENTIALS);
    }
    let out = cmd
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

/// Make the head of `branch` of `remote_url` available in the clone `dir` as
/// `origin/<branch>`, with the history `git merge` needs: the depth-1 clone is made whole
/// first, since a shallow clone and a shallow branch have no merge base. Returns the sha.
/// Used by the Rebase step, which merges the default branch into a feature branch.
pub fn fetch_merge_head(remote_url: &str, dir: &Path, branch: &str) -> Result<String> {
    let run = |args: &[&str]| -> Result<()> {
        let mut cmd = Command::new("git");
        if remote_url.starts_with("https://github.com/") {
            cmd.args(GH_CREDENTIALS);
        }
        let out = cmd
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
        Ok(())
    };
    if git(dir, &["rev-parse", "--is-shallow-repository"])? == "true" {
        run(&["fetch", "--unshallow", "--no-tags", "origin"])?;
    }
    let spec = format!("+refs/heads/{branch}:refs/remotes/origin/{branch}");
    run(&["fetch", "--no-tags", "origin", &spec])?;
    git(
        dir,
        &["rev-parse", &format!("refs/remotes/origin/{branch}")],
    )
}
