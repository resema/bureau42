//! On, off, the end; the one rule for "is it on".

use std::time::{Duration, SystemTime};

/// The period of auto mode that was switched on last.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub on_since: SystemTime,
    pub ends_at: SystemTime,
    pub period: i64,
}

/// A blocking handle on the one switch in the database.
pub struct Switch;

impl Switch {
    /// Connect to the database at `url`, which is migrated already.
    pub fn open(url: &str) -> Result<Switch, String> {
        todo!()
    }

    /// Switch on for `lasting` from now. Refused without it.
    pub fn on(&self, lasting: Option<Duration>) -> Result<(), String> {
        todo!()
    }

    pub fn off(&self) -> Result<(), String> {
        todo!()
    }

    /// Before the end and not switched off, by the database's clock.
    pub fn is_on(&self) -> Result<bool, String> {
        todo!()
    }

    /// `None` when auto mode was never switched on.
    pub fn state(&self) -> Result<Option<State>, String> {
        todo!()
    }
}
