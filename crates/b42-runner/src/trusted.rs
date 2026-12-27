//! What the host does with a clone after an agent had it (SYS-61).
//!
//! The agent writes the clone, `.git` included: config, hooks and attributes can name programs.
//! So the host runs no git command in it. It fetches the commits into a bare repository it made
//! itself and works there. Of the clone only `git upload-pack` runs, which git keeps safe for
//! a repository that is not trusted: it takes programs from the protected configuration only.

use anyhow::{Context, Result, bail};
use b42_gh::limit::git_output;
use std::path::Path;
use std::process::{Command, Stdio};

/// A daemon-owned bare repository holding the commits of an agent's clone. `HEAD` is the
/// clone's `HEAD`.
pub struct Trusted {
    dir: tempfile::TempDir,
}

impl Trusted {
    pub fn of(clone: &Path) -> Result<Trusted> {
        let git_dir = std::path::absolute(clone)?.join(".git");
        check_git_dir(&git_dir)?;
        let repo = Trusted {
            dir: tempfile::tempdir().context("cannot create a temporary directory")?,
        };
        // No template: no hooks.
        repo.git(&["init", "--quiet", "--bare", "--template="])?;
        let mut fetch = repo.command();
        fetch
            .args([
                "fetch",
                "--quiet",
                "--no-tags",
                // The clone has depth 1.
                "--update-shallow",
                // `--strict`: this directory, not a `.git` inside or beside it.
                "--upload-pack=git upload-pack --strict",
                "--",
            ])
            .arg(&git_dir)
            .args([
                "+HEAD:refs/b42/head",
                // The base of the run, should the agent have moved away from it.
                "+refs/remotes/origin/*:refs/b42/origin/*",
            ]);
        output(&mut fetch, "fetch")?;
        repo.git(&["update-ref", "--no-deref", "HEAD", "refs/b42/head"])?;
        Ok(repo)
    }

    /// A git command in the trusted repository.
    pub fn command(&self) -> Command {
        let mut cmd = Command::new("git");
        cmd.current_dir(self.dir.path())
            .arg("--git-dir")
            .arg(self.dir.path())
            // A promisor remote the clone names must not be asked for a missing object.
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null());
        cmd
    }

    /// The trimmed output of a git command in the trusted repository.
    pub fn git(&self, args: &[&str]) -> Result<String> {
        let mut cmd = self.command();
        cmd.args(args);
        let out = output(&mut cmd, args.first().unwrap_or(&""))?;
        Ok(out.trim().to_owned())
    }
}

fn output(cmd: &mut Command, what: &str) -> Result<String> {
    let out = git_output(cmd, what, None)?;
    if !out.status.success() {
        bail!(
            "git {what} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `.git` is a directory that holds everything it names: nothing in it leads to another place
/// on the host, whose commits would then be read and pushed.
fn check_git_dir(git_dir: &Path) -> Result<()> {
    let refused = |p: &Path| format!("refusing the agent's clone: {}", p.display());
    let meta = std::fs::symlink_metadata(git_dir).with_context(|| refused(git_dir))?;
    if !meta.is_dir() {
        bail!("{} is not a directory", refused(git_dir));
    }
    // Asked by name, so a case-insensitive file system answers as it would answer git.
    for name in [
        "commondir",
        "objects/info/alternates",
        "objects/info/http-alternates",
    ] {
        let path = git_dir.join(name);
        if path.symlink_metadata().is_ok() {
            bail!("{} leads elsewhere", refused(&path));
        }
    }
    only_files_and_directories(git_dir)
}

/// No symlink, and no pipe that would block the daemon.
fn only_files_and_directories(dir: &Path) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            only_files_and_directories(&entry.path())?;
        } else if !kind.is_file() {
            bail!(
                "refusing the agent's clone: {} is not a plain file",
                entry.path().display()
            );
        }
    }
    Ok(())
}
