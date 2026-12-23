//! The feature lane of G2 (slice F1): the `features` row, its state machine
//! and intake of issues labelled `feature` (SYS-16). Shape, Design and Cut
//! come in later slices.
//!
//! It is a crate of its own, next to `b42-bug`: it reuses the bug lane's
//! `RepoRef` and `Issue` types (so it depends on `b42-bug`, not the other
//! way round), and the daemon and the CLI need it without the bug lane's
//! runner, policy and CI ports.

pub mod fakes;
pub mod intake;
pub mod ports;
pub mod shape;
pub mod state;
pub mod store;

pub use intake::{intake, intake_all};
pub use ports::{Answer, DesignHost, FeatureForge, FeatureInbox};
pub use shape::{FeatureLane, Outcome, Ports};
pub use state::State;
