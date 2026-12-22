//! The one helper every GitHub call goes through: `gh api` and `gh run`.

use anyhow::{Result, anyhow};
use serde_json::Value;
use tokio::process::Command;

#[derive(Debug, Clone)]
pub struct Gh {
    pub bin: String,
}

impl Default for Gh {
    fn default() -> Self {
        Gh { bin: "gh".into() }
    }
}

/// A failed `gh` call; `http` is the status `gh` printed, if any.
#[derive(Debug)]
pub struct GhError {
    pub http: Option<u16>,
    pub text: String,
}

impl std::fmt::Display for GhError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.text.trim())
    }
}

impl std::error::Error for GhError {}

/// `gh: Not Found (HTTP 404)` -> 404.
fn http_status(stderr: &str) -> Option<u16> {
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
    /// The arguments of `gh api -X <method> <path> -f k=v ...`.
    pub fn api_args(method: &str, path: &str, fields: &[(&str, &str)]) -> Vec<String> {
        let mut a: Vec<String> = ["api", "-X", method, path].map(String::from).into();
        for (k, v) in fields {
            a.push("-f".into());
            a.push(format!("{k}={v}"));
        }
        a
    }

    async fn output(&self, args: &[String]) -> Result<String, GhError> {
        let out = Command::new(&self.bin)
            .args(args)
            .stdin(std::process::Stdio::null())
            .output()
            .await
            .map_err(|e| GhError {
                http: None,
                text: format!("cannot run {}: {e}", self.bin),
            })?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        if out.status.success() {
            return Ok(stdout);
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        Err(GhError {
            http: http_status(&stderr),
            text: format!("gh {}: {stderr}{stdout}", args.join(" ")),
        })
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn enc_keeps_slashes_and_encodes_the_rest() {
        assert_eq!(enc("a b/c#d"), "a%20b/c%23d");
    }

    #[test]
    fn the_status_comes_from_stderr() {
        assert_eq!(http_status("gh: Not Found (HTTP 404)"), Some(404));
        assert_eq!(http_status("boom"), None);
    }
}
