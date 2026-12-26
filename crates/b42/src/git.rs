//! Git operations against a remote URL, by shelling out to the `git` CLI.

use anyhow::{Context, Result, bail};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// A remote repository reached through the `git` CLI.
pub struct Remote {
    pub url: String,
    /// Extra environment for every git call (tests set an identity here).
    pub env: Vec<(String, String)>,
}

impl Remote {
    pub fn new(url: impl Into<String>) -> Remote {
        Remote {
            url: url.into(),
            env: Vec::new(),
        }
    }

    fn run(&self, dir: Option<&Path>, args: &[&str], stdin: Option<&str>) -> Result<String> {
        let mut cmd = Command::new("git");
        cmd.args(args)
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(d) = dir {
            cmd.current_dir(d);
        }
        let mut child = cmd.spawn().context("cannot run git")?;
        if let Some(s) = stdin {
            child
                .stdin
                .take()
                .context("git stdin")?
                .write_all(s.as_bytes())?;
        }
        let out = child.wait_with_output()?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let line = err
                .lines()
                .find(|l| l.starts_with("fatal:") || l.starts_with("error:"))
                .or_else(|| err.lines().rev().find(|l| !l.trim().is_empty()));
            bail!("git {} failed: {}", args[0], line.unwrap_or("no message"));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// `(sha, ref)` pairs from `git ls-remote` for the given patterns.
    fn ls_remote(&self, args: &[&str]) -> Result<Vec<(String, String)>> {
        // Options must come before the repository: ls-remote stops at the first operand.
        let (opts, patterns): (Vec<&str>, Vec<&str>) =
            args.iter().partition(|a| a.starts_with("--"));
        let mut a = vec!["ls-remote"];
        a.extend(opts);
        a.push(self.url.as_str());
        a.extend(patterns);
        let out = self.run(None, &a, None)?;
        Ok(out
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(s, r)| (s.to_string(), r.to_string()))
            .collect())
    }

    fn scratch(&self) -> Result<tempfile::TempDir> {
        let dir = tempfile::tempdir().context("cannot create a temporary directory")?;
        self.run(Some(dir.path()), &["init", "--quiet"], None)?;
        Ok(dir)
    }

    /// The commit the `baseline` tag points to, if the remote has that tag.
    pub fn baseline_commit(&self) -> Result<Option<String>> {
        let refs = self.ls_remote(&["refs/tags/baseline", "refs/tags/baseline^{}"])?;
        // An annotated tag lists its commit under the peeled `^{}` name.
        let peeled = refs.iter().find(|(_, r)| r.ends_with("^{}"));
        let plain = refs.iter().find(|(_, r)| r == "refs/tags/baseline");
        Ok(peeled.or(plain).map(|(s, _)| s.clone()))
    }

    /// The commit `refs/heads/main` points to.
    pub fn main_commit(&self) -> Result<Option<String>> {
        let refs = self.ls_remote(&["refs/heads/main"])?;
        Ok(refs.into_iter().next().map(|(s, _)| s))
    }

    /// Names of all remote branches.
    pub fn branches(&self) -> Result<Vec<String>> {
        let refs = self.ls_remote(&["--heads"])?;
        Ok(refs
            .into_iter()
            .filter_map(|(_, r)| r.strip_prefix("refs/heads/").map(String::from))
            .collect())
    }

    /// Force `main` to `sha`, a commit that is reachable from the `baseline` tag.
    pub fn force_main_to_baseline(&self, sha: &str) -> Result<()> {
        let dir = self.scratch()?;
        let d = Some(dir.path());
        self.run(
            d,
            &[
                "fetch",
                "--quiet",
                "--no-tags",
                &self.url,
                "+refs/tags/baseline:refs/tags/baseline",
            ],
            None,
        )?;
        let want = self.run(d, &["rev-parse", "baseline^{commit}"], None)?;
        if want.trim() != sha {
            bail!("baseline tag moved during the reset");
        }
        let spec = format!("{sha}:refs/heads/main");
        self.run(d, &["push", "--quiet", "--force", &self.url, &spec], None)?;
        Ok(())
    }

    /// Delete one remote branch.
    pub fn delete_branch(&self, name: &str) -> Result<()> {
        let dir = self.scratch()?;
        let r = format!("refs/heads/{name}");
        self.run(
            Some(dir.path()),
            &["push", "--quiet", &self.url, "--delete", &r],
            None,
        )?;
        Ok(())
    }

    /// Apply `patch` on top of `main`, commit it as `message` and push `main`
    /// (fast-forward). Returns the new commit.
    pub fn commit_patch_to_main(&self, patch: &str, message: &str) -> Result<String> {
        let dir = tempfile::tempdir().context("cannot create a temporary directory")?;
        let path = dir.path().join("clone");
        let p = path.to_str().context("temporary path is not UTF-8")?;
        self.run(
            None,
            &["clone", "--quiet", "--branch", "main", &self.url, p],
            None,
        )?;
        let d = Some(path.as_path());
        self.run(d, &["apply", "--index", "-"], Some(patch))?;
        self.run(
            d,
            &[
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "-m",
                message,
            ],
            None,
        )?;
        self.run(d, &["push", "--quiet", "origin", "main"], None)?;
        Ok(self
            .run(d, &["rev-parse", "HEAD"], None)?
            .trim()
            .to_string())
    }

    /// Append `block` to `file` on `main`, commit it as `message` and push (fast-forward).
    /// Refused when the file does not hold `needle` or already ends in `block`. Returns the
    /// new commit.
    pub fn append_to_main(
        &self,
        file: &str,
        needle: &str,
        block: &str,
        message: &str,
    ) -> Result<String> {
        let dir = tempfile::tempdir().context("cannot create a temporary directory")?;
        let path = dir.path().join("clone");
        let p = path.to_str().context("temporary path is not UTF-8")?;
        self.run(
            None,
            &["clone", "--quiet", "--branch", "main", &self.url, p],
            None,
        )?;
        // What is on `main` was written by agents too: no symlink out of the clone (SYS-61).
        let text = b42_confined::read_to_string(&path, file)
            .with_context(|| format!("no {file} on main"))?;
        if !text.contains(needle) {
            return crate::refuse(format!("{file} on main has no `{needle}`"));
        }
        if text.ends_with(block) {
            return crate::refuse(format!("{file} on main already has the change"));
        }
        b42_confined::write(&path, file, (text + block).as_bytes())?;
        let d = Some(path.as_path());
        self.run(d, &["add", "--", file], None)?;
        self.run(
            d,
            &[
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "-m",
                message,
            ],
            None,
        )?;
        self.run(d, &["push", "--quiet", "origin", "main"], None)?;
        Ok(self
            .run(d, &["rev-parse", "HEAD"], None)?
            .trim()
            .to_string())
    }
}
