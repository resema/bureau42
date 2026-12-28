//! The feature lane of G2 (G2.F1): the `features` row, its state machine
//! and intake of issues labelled `feature` (SYS-16). Shape (F3),
//! Design (F4) and Cut (F5) are in `shape.rs`, `design.rs` and `cut.rs`.
//!
//! It is a crate of its own, next to `b42-bug`: it reuses the bug lane's
//! `RepoRef` and `Issue` types (so it depends on `b42-bug`, not the other
//! way round), and the daemon and the CLI need it without the bug lane's
//! runner, policy and CI ports.

pub mod accept;
pub mod brief;
pub mod check;
pub mod cut;
pub mod design;
pub mod fakes;
pub mod ids;
pub mod intake;
pub mod milestone;
pub mod monitor;
pub mod names;
pub mod ports;
pub mod rebase;
pub mod requirements;
pub mod roadmap;
pub mod sched;
pub mod shape;
pub mod state;
pub mod store;
pub mod story;

pub use intake::{intake, intake_all};
pub use ports::{Answer, DesignHost, FeatureForge, FeatureInbox};
pub use shape::{FeatureLane, Outcome, Ports};
pub use state::State;
