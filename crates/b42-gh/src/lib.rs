//! The one helper every `gh` call goes through (`gh api`, `gh run`, `gh pr`,
//! ...): the binary, its environment, the error mapping. It has no b42
//! dependencies, so the merge queue, the wiring and the CLI can all use it.

use anyhow::{Result, anyhow};
use serde_json::Value;
use std::process::{Command as StdCommand, Output, Stdio};
use tokio::process::Command;

/// How to run `gh`. `env` is added to the inherited environment (for example
/// `GH_CONFIG_DIR`); it is empty by default, so `gh` sees what we see.
#[derive(Debug, Clone)]
pub struct Gh {
    pub bin: String,
    pub env: Vec<(String, String)>,
}

impl Default for Gh {
    fn default() -> Self {
        Gh::with_bin("gh")
    }
}

/// A failed `gh` call; `http` is the status `gh` printed, if any.
#[derive(Debug)]
pub struct GhError {
    pub http: Option<u16>,
    /// The arguments, space-joined.
    pub args: String,
    pub stderr: String,
    pub stdout: String,
    /// Set when `gh` could not be started at all.
    pub spawn: Option<String>,
}

impl GhError {
    /// What `gh` printed: stderr, then stdout (some errors come as JSON on
    /// stdout). For a `gh` that could not start, the reason.
    pub fn detail(&self) -> String {
        match &self.spawn {
            Some(s) => s.clone(),
            None => format!("{}{}", self.stderr, self.stdout),
        }
    }

    /// The last non-empty line of stderr, where `gh` puts its message.
    pub fn last_line(&self) -> Option<&str> {
        self.stderr.lines().rev().find(|l| !l.trim().is_empty())
    }
}

impl std::fmt::Display for GhError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.spawn {
            Some(s) => f.write_str(s.trim()),
            None => write!(f, "gh {}: {}", self.args, self.detail().trim()),
        }
    }
}

impl std::error::Error for GhError {}

/// Spawn attempts when the binary is briefly busy (see `is_text_file_busy`).
const SPAWN_TRIES: u32 = 5;
const SPAWN_RETRY_PAUSE: std::time::Duration = std::time::Duration::from_millis(20);

/// ETXTBSY: on Linux, exec of a file fails while any process still holds it
/// open for writing. A script written and run at once can hit this when a
/// concurrent fork (another thread) briefly inherits the write fd before its
/// own exec closes it. It clears within milliseconds, so spawn is retried.
pub fn is_text_file_busy(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::ExecutableFileBusy
}

/// `gh: Not Found (HTTP 404)` -> 404.
pub fn http_status(stderr: &str) -> Option<u16> {
    let i = stderr.rfind("(HTTP ")? + 6;
    stderr.get(i..i + 3)?.parse().ok()
}

/// Percent-encode everything but unreserved characters and `/`.
pub fn enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

impl Gh {
    pub fn with_bin(bin: impl Into<String>) -> Gh {
        Gh {
            bin: bin.into(),
            env: Vec::new(),
        }
    }

    pub fn with_env(mut self, key: &str, value: &str) -> Gh {
        self.env.push((key.into(), value.into()));
        self
    }

    /// The arguments of `gh api -X <method> <path> -f k=v ...`.
    pub fn api_args(method: &str, path: &str, fields: &[(&str, &str)]) -> Vec<String> {
        let mut a: Vec<String> = ["api", "-X", method, path].map(String::from).into();
        for (k, v) in fields {
            a.push("-f".into());
            a.push(format!("{k}={v}"));
        }
        a
    }

    fn finish(&self, args: &[String], out: std::io::Result<Output>) -> Result<String, GhError> {
        let joined = args.join(" ");
        let out = out.map_err(|e| GhError {
            http: None,
            args: joined.clone(),
            stderr: String::new(),
            stdout: String::new(),
            spawn: Some(format!("cannot run {}: {e}", self.bin)),
        })?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        if out.status.success() {
            return Ok(stdout);
        }
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        Err(GhError {
            http: http_status(&stderr),
            args: joined,
            stderr,
            stdout,
            spawn: None,
        })
    }

    /// Run `gh <args>`; stdout on success.
    pub async fn output(&self, args: &[String]) -> Result<String, GhError> {
        let mut c = Command::new(&self.bin);
        c.args(args).envs(self.env.iter().map(|(k, v)| (k, v)));
        c.stdin(Stdio::null());
        let mut tries = 1;
        let out = loop {
            let out = c.output().await;
            match &out {
                Err(e) if is_text_file_busy(e) && tries < SPAWN_TRIES => {
                    tries += 1;
                    tokio::time::sleep(SPAWN_RETRY_PAUSE).await;
                }
                _ => break out,
            }
        };
        self.finish(args, out)
    }

    /// `output` for synchronous callers.
    pub fn output_blocking(&self, args: &[String]) -> Result<String, GhError> {
        let mut c = StdCommand::new(&self.bin);
        c.args(args).envs(self.env.iter().map(|(k, v)| (k, v)));
        c.stdin(Stdio::null());
        let mut tries = 1;
        let out = loop {
            let out = c.output();
            match &out {
                Err(e) if is_text_file_busy(e) && tries < SPAWN_TRIES => {
                    tries += 1;
                    std::thread::sleep(SPAWN_RETRY_PAUSE);
                }
                _ => break out,
            }
        };
        self.finish(args, out)
    }

    /// `gh api`, stdout parsed as JSON (`null` for an empty answer).
    pub async fn api(
        &self,
        method: &str,
        path: &str,
        fields: &[(&str, &str)],
    ) -> Result<Value, GhError> {
        let s = self.output(&Self::api_args(method, path, fields)).await?;
        Ok(serde_json::from_str(&s).unwrap_or(Value::Null))
    }

    /// `gh api` that treats a 404 as `None`.
    pub async fn api_opt(&self, path: &str) -> Result<Option<Value>> {
        match self.api("GET", path, &[]).await {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.http == Some(404) => Ok(None),
            Err(e) => Err(anyhow!(e)),
        }
    }

    /// Any other `gh` subcommand (`run download`, `run view`).
    pub async fn run(&self, args: &[&str]) -> Result<String, GhError> {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        self.output(&a).await
    }

    /// `run` for synchronous callers.
    pub fn run_blocking(&self, args: &[&str]) -> Result<String, GhError> {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        self.output_blocking(&a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A fake `gh`: prints its arguments and `$B42_T` on stdout, and fails
    /// with `(HTTP 404)` when the first argument is `missing`.
    fn fake() -> (tempfile::TempDir, Gh) {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("gh");
        std::fs::write(
            &p,
            "#!/bin/sh\nif [ \"$1\" = missing ] || [ \"$4\" = missing ]; then echo 'gh: Not Found (HTTP 404)' >&2; echo '{\"m\":1}'; exit 1; fi\n\
             if [ \"$1\" = silent ]; then exit 1; fi\n\
             cat >/dev/null\necho \"$* env=$B42_T\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        let gh = Gh::with_bin(p.display().to_string());
        (d, gh)
    }

    #[test]
    fn api_args_put_fields_after_the_path() {
        assert_eq!(
            Gh::api_args(
                "POST",
                "repos/o/r/pulls",
                &[("title", "T"), ("head", "bug/7")]
            ),
            [
                "api",
                "-X",
                "POST",
                "repos/o/r/pulls",
                "-f",
                "title=T",
                "-f",
                "head=bug/7"
            ]
        );
    }

    #[test]
    fn only_text_file_busy_is_retried() {
        assert!(is_text_file_busy(&std::io::Error::from(
            std::io::ErrorKind::ExecutableFileBusy
        )));
        assert!(!is_text_file_busy(&std::io::Error::from(
            std::io::ErrorKind::NotFound
        )));
        #[cfg(target_os = "linux")]
        assert!(is_text_file_busy(&std::io::Error::from_raw_os_error(26)));
    }

    #[test]
    fn enc_keeps_slashes_and_encodes_the_rest() {
        assert_eq!(enc("a b/c#d"), "a%20b/c%23d");
    }

    #[test]
    fn the_status_comes_from_stderr() {
        assert_eq!(http_status("gh: Not Found (HTTP 404)"), Some(404));
        assert_eq!(http_status("boom"), None);
    }

    #[tokio::test]
    async fn args_and_env_reach_gh_and_stdin_is_closed() {
        let (_d, gh) = fake();
        let gh = gh.with_env("B42_T", "x1");
        assert_eq!(gh.run(&["pr", "list"]).await.unwrap(), "pr list env=x1\n");
        assert_eq!(gh.run_blocking(&["a", "b"]).unwrap(), "a b env=x1\n");
    }

    #[tokio::test]
    async fn a_failure_keeps_the_status_stderr_stdout_and_args() {
        let (_d, gh) = fake();
        let e = gh.run(&["missing", "x"]).await.unwrap_err();
        assert_eq!(e.http, Some(404));
        assert_eq!(e.detail(), "gh: Not Found (HTTP 404)\n{\"m\":1}\n");
        assert_eq!(e.last_line(), Some("gh: Not Found (HTTP 404)"));
        assert_eq!(
            e.to_string(),
            "gh missing x: gh: Not Found (HTTP 404)\n{\"m\":1}"
        );
        assert!(gh.api_opt("missing").await.unwrap().is_none());
        let e = gh.run_blocking(&["silent"]).unwrap_err();
        assert_eq!((e.http, e.last_line()), (None, None));
    }

    #[tokio::test]
    async fn a_missing_binary_is_reported_and_404_is_none() {
        let gh = Gh::with_bin("/nonexistent/gh");
        let e = gh.run(&["x"]).await.unwrap_err();
        assert!(e.to_string().starts_with("cannot run /nonexistent/gh:"));
        assert_eq!(e.http, None);
        assert!(gh.run_blocking(&["x"]).is_err());
    }
}
