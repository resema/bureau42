//! The Board: what needs the owner, what runs, what shipped today (SYS-28).
//!
//! The screen draws a [`BoardView`]. Fake data (`demo`) fills it today; reading
//! Postgres will fill the same struct later, so the renderer does not change.

pub mod demo;
pub mod model;
pub mod render;
pub mod tui;

pub use model::{BoardView, NeedsYou, RunState, Running, Shipped};
