//! Secrets in the macOS Keychain, through `security`. A value is never an argument of a
//! process: it is read from stdout and written through stdin (`security -i`).

use anyhow::{Context, Result, bail};
use std::io::Write;
use std::process::{Command, Stdio};

/// The generic password `item`; `None` when it is missing or empty.
pub fn read(item: &str) -> Result<Option<String>> {
    let out = Command::new("security")
        .args(["find-generic-password", "-s", item, "-w"])
        .output()
        .context("cannot run `security`")?;
    let value = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    Ok((out.status.success() && !value.is_empty()).then_some(value))
}

/// Store `value` as the generic password `item`, replacing an old one. Only letters and
/// digits (and `-`, `_`) are taken: the value is part of a command line that `security -i`
/// parses.
pub fn write(item: &str, value: &str) -> Result<()> {
    let plain = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    if !plain(item) || !plain(value) {
        bail!("cannot store Keychain item {item}: unexpected characters");
    }
    let mut child = Command::new("security")
        .arg("-i")
        .stdin(Stdio::piped())
        // `security` can repeat a command it cannot run, with the value in it.
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot run `security`")?;
    child
        .stdin
        .take()
        .context("no stdin for `security`")?
        .write_all(format!("add-generic-password -U -a bureau42 -s {item} -w {value}\n").as_bytes())
        .context("cannot write to `security`")?;
    child.wait().context("cannot run `security`")?;
    // The exit code of `security -i` does not say whether the command worked.
    if read(item)?.as_deref() != Some(value) {
        bail!("cannot store Keychain item {item}");
    }
    Ok(())
}

/// Remove the generic password `item`; a missing one is fine.
pub fn delete(item: &str) -> Result<()> {
    Command::new("security")
        .args(["delete-generic-password", "-s", item])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("cannot run `security`")?;
    Ok(())
}
