//! `b42 install <sha>` (SYS-137, ADR-0059): a built release installed by hand.

use crate::deploy::{Settings, State};
use anyhow::Result;
use b42_inbox::Notifier;

/// Install the built release `sha`, after ending a deploy or install that died. Returns the
/// state the install ended in.
pub async fn install(s: &Settings, sha: &str, notifier: &dyn Notifier) -> Result<State> {
    todo!()
}
