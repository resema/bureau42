//! The bug lane (G1.S4, core): intake, reproduce, red proof, fix, green
//! proof, merge, close. Everything outside the lane sits behind the traits in
//! [`ports`]; [`fakes`] implements them for tests.

pub mod adoption;
pub mod ci_outage;
pub mod fakes;
pub mod handoff;
pub mod junit;
pub mod lane;
pub mod playbook;
pub mod policy;
pub mod ports;
pub mod prompts;
pub mod question;
pub mod store;
pub mod stubs;
pub mod testid;

pub use lane::{Lane, Outcome, Ports};
