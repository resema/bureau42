//! The `b42` command line: demo reset and seed (SYS-13) and the pieces they use.

pub mod adopt;
pub mod agent_choice;
pub mod auto;
pub mod demo;
pub mod deploy;
pub mod feature;
pub mod forge;
pub mod git;
pub mod install;
pub mod milestone_report;
pub mod observer;
pub mod pause;
pub mod rehearsal;
pub mod release;
pub mod report;
pub mod restart;
pub mod seeds;
pub mod status;
pub mod stuck;
pub mod supervise;
pub mod target;

/// A refusal: the command was not run because a precondition does not hold.
/// The binary exits with 2 for it and with 1 for any other error.
#[derive(Debug)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

pub fn refuse<T>(msg: impl Into<String>) -> anyhow::Result<T> {
    Err(Refused(msg.into()).into())
}
