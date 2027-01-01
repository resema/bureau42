//! bureau42's own herdr instance (ADR-0004): every herdr call of bureau42
//! goes through [`Herdr`], which points herdr at `$B42_HOME/herdr` and never
//! lets it see the owner's herdr (`~/.config/herdr`, its sockets, sessions or
//! plugins).

pub mod feature_ws;
pub mod instance;
pub mod layout;
pub mod panes;
pub mod test_parent;
pub mod tokens;

use anyhow::{Context, Result, bail};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What herdr sets in the environment of its panes. Inherited by a process
/// started in the owner's herdr, and never passed on.
pub const HERDR_VARS: [&str; 8] = [
    "HERDR_SOCKET_PATH",
    "HERDR_ENV",
    "HERDR_PANE_ID",
    "HERDR_TAB_ID",
    "HERDR_WORKSPACE_ID",
    "HERDR_BIN_PATH",
    "HERDR_SESSION",
    "HERDR_CONFIG_PATH",
];

/// Whether the inherited variable turns color off, as an agent shell sets it
/// for its own commands. Never passed on: the panes would lose their colors
/// (bug #411). A value that turns color on stays.
fn turns_color_off(name: &str, value: Option<OsString>) -> bool {
    let Some(value) = value else { return false };
    match name {
        "NO_COLOR" => true,
        "FORCE_COLOR" => value == "0" || value == "false",
        "CLICOLOR" => value == "0",
        _ => false,
    }
}

/// bureau42's home: `$B42_HOME` or `~/.local/share/bureau42`.
pub fn home_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("B42_HOME") {
        return d.into();
    }
    let home = std::env::var_os("HOME").unwrap_or_else(|| ".".into());
    PathBuf::from(home).join(".local/share/bureau42")
}

/// A handle on bureau42's herdr instance.
#[derive(Debug, Clone)]
pub struct Herdr {
    bin: OsString,
    /// Used as `XDG_CONFIG_HOME`: herdr keeps config, plugins, sessions and
    /// its socket in `<dir>/herdr`.
    dir: PathBuf,
    /// Extra environment for processes this handle starts (the server, and
    /// through it the panes).
    env: Vec<(String, String)>,
    /// How often, and with which pause, `b42 up` asks again about a pane (see [`panes::holds`]).
    /// ASSUMPTION: a herdr that just started answers `process-info` within 5 s.
    asks: (u32, std::time::Duration),
}

impl Herdr {
    /// The instance whose directory is `<home>/herdr`.
    pub fn at(home: &Path) -> Result<Herdr> {
        let dir = home.join("herdr");
        if let Some(user_home) = std::env::var_os("HOME") {
            let owners = Path::new(&user_home).join(".config");
            if dir.starts_with(owners.join("herdr")) || dir == owners {
                bail!(
                    "{} would use the owner's herdr config; choose another B42_HOME",
                    dir.display()
                );
            }
        }
        Ok(Herdr {
            bin: "herdr".into(),
            dir,
            env: vec![],
            asks: (25, std::time::Duration::from_millis(200)),
        })
    }

    /// The instance of `B42_HOME`.
    pub fn from_env() -> Result<Herdr> {
        Herdr::at(&home_dir())
    }

    pub fn with_bin(mut self, bin: impl Into<OsString>) -> Herdr {
        self.bin = bin.into();
        self
    }

    pub fn with_asks(mut self, times: u32, pause: std::time::Duration) -> Herdr {
        self.asks = (times, pause);
        self
    }

    pub fn with_env(mut self, key: &str, value: &str) -> Herdr {
        self.env.push((key.into(), value.into()));
        self
    }

    /// The directory used as `XDG_CONFIG_HOME`.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Where herdr reads the instance's config.
    pub fn config_file(&self) -> PathBuf {
        self.dir.join("herdr/config.toml")
    }

    /// The API socket of the instance's server.
    pub fn socket(&self) -> PathBuf {
        self.dir.join("herdr/herdr.sock")
    }

    /// `herdr <args>` for this instance: `XDG_CONFIG_HOME` set, every
    /// `HERDR_*` removed, and so is what turns color off.
    pub fn command<I, S>(&self, args: I) -> Command
    where
        I: IntoIterator<Item = S>,
        S: AsRef<std::ffi::OsStr>,
    {
        let mut c = Command::new(&self.bin);
        c.args(args);
        for v in HERDR_VARS {
            c.env_remove(v);
        }
        for v in ["NO_COLOR", "FORCE_COLOR", "CLICOLOR"] {
            if turns_color_off(v, std::env::var_os(v)) {
                c.env_remove(v);
            }
        }
        c.env("XDG_CONFIG_HOME", &self.dir);
        for (k, v) in &self.env {
            c.env(k, v);
        }
        c
    }

    /// Run a herdr command and return its stdout; an error carries stderr
    /// (or the JSON error herdr prints on stdout).
    pub fn run(&self, args: &[&str]) -> Result<String> {
        let mut tries = 1;
        let out = loop {
            let out = self.command(args).stdin(Stdio::null()).output();
            match &out {
                // ETXTBSY: a just-written fake script can be briefly busy on
                // Linux while another thread forks; retry, see b42-gh.
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 5 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                _ => break out,
            }
        };
        let out = out.with_context(|| format!("cannot run {}", self.bin.to_string_lossy()))?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        if !out.status.success() {
            bail!(
                "herdr {}: {}{}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr).trim(),
                stdout.trim()
            );
        }
        Ok(stdout)
    }

    /// One request on the instance's API socket (`{"id","method","params"}`, one JSON line each
    /// way), for what the `herdr` CLI does not offer (`tab.move`). Returns the `result`.
    pub fn call(&self, method: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        use std::io::{BufRead, BufReader, Write};
        let budget = Some(std::time::Duration::from_secs(5));
        let mut sock = std::os::unix::net::UnixStream::connect(self.socket())
            .with_context(|| format!("cannot reach {}", self.socket().display()))?;
        sock.set_read_timeout(budget)?;
        sock.set_write_timeout(budget)?;
        let req = serde_json::json!({"id": "b42", "method": method, "params": params});
        writeln!(sock, "{req}")?;
        let mut line = String::new();
        BufReader::new(sock).read_line(&mut line)?;
        let v: serde_json::Value =
            serde_json::from_str(&line).with_context(|| format!("{method}: reply is not JSON"))?;
        if let Some(e) = v.get("error") {
            bail!("{method}: {e}");
        }
        Ok(v["result"].clone())
    }

    /// Like [`Herdr::run`], but gives up after `budget`: the child is killed
    /// and the call is an error.
    pub fn run_within(&self, args: &[&str], budget: std::time::Duration) -> Result<String> {
        let mut tries = 1;
        let mut child = loop {
            let spawned = self
                .command(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn();
            match spawned {
                // ETXTBSY, as in `run`.
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 5 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                other => {
                    break other
                        .with_context(|| format!("cannot run {}", self.bin.to_string_lossy()))?;
                }
            }
        };
        let start = std::time::Instant::now();
        loop {
            if child.try_wait()?.is_some() {
                break;
            }
            if start.elapsed() >= budget {
                let _ = child.kill();
                let _ = child.wait();
                bail!("herdr {}: no answer in {:?}", args.join(" "), budget);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let out = child.wait_with_output()?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        if !out.status.success() {
            bail!(
                "herdr {}: {}{}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr).trim(),
                stdout.trim()
            );
        }
        Ok(stdout)
    }

    /// Whether the instance's server answers. Never starts one.
    pub fn running(&self) -> bool {
        self.socket().exists() && self.run(&["workspace", "list"]).is_ok()
    }
}
