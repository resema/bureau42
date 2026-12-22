//! Toasts for new Inbox items (SYS-11).

use b42_herdr::Herdr;
use std::process::{Command, Stdio};

/// Tells the owner that an item was raised.
pub trait Notifier: Send + Sync {
    fn notify(&self, title: &str, body: &str);
}

/// Shows a toast in bureau42's own herdr with `herdr notification show`.
///
/// Does nothing when that herdr is not running (no socket in its directory)
/// or cannot be started. A toast must never fail an `add`, and never reaches
/// the owner's herdr.
pub struct HerdrNotifier {
    herdr: Option<Herdr>,
}

impl HerdrNotifier {
    pub fn new(herdr: Herdr) -> Self {
        HerdrNotifier { herdr: Some(herdr) }
    }

    /// The instance of `B42_HOME`.
    pub fn from_env() -> Self {
        HerdrNotifier {
            herdr: Herdr::from_env().ok(),
        }
    }

    /// The command line, or `None` when the instance is not running.
    pub fn command(&self, title: &str, body: &str) -> Option<Command> {
        let herdr = self.herdr.as_ref()?;
        if !herdr.socket().exists() {
            return None;
        }
        let mut cmd = herdr.command(["notification", "show", title, "--body", body]);
        cmd.args(["--sound", "request"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Some(cmd)
    }
}

impl Notifier for HerdrNotifier {
    fn notify(&self, title: &str, body: &str) {
        if let Some(mut cmd) = self.command(title, body) {
            let _ = cmd.status();
        }
    }
}
