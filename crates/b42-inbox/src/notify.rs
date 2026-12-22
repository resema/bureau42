//! Toasts for new Inbox items (SYS-11).

use std::process::{Command, Stdio};

/// Tells the owner that an item was raised.
pub trait Notifier: Send + Sync {
    fn notify(&self, title: &str, body: &str);
}

/// Shows a herdr toast by running `herdr notification show`.
///
/// Does nothing when `HERDR_SOCKET_PATH` is unset (no herdr session) or the
/// herdr binary cannot be started. A toast must never fail an `add`.
pub struct HerdrNotifier;

impl HerdrNotifier {
    /// The command line, or `None` outside a herdr session.
    pub fn command(title: &str, body: &str) -> Option<Command> {
        std::env::var_os("HERDR_SOCKET_PATH")?;
        let bin = std::env::var_os("HERDR_BIN_PATH").unwrap_or_else(|| "herdr".into());
        let mut cmd = Command::new(bin);
        cmd.args(["notification", "show", title, "--body", body])
            .args(["--sound", "request"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Some(cmd)
    }
}

impl Notifier for HerdrNotifier {
    fn notify(&self, title: &str, body: &str) {
        if let Some(mut cmd) = Self::command(title, body) {
            let _ = cmd.status();
        }
    }
}
