//! The bureau42 panel and the steps panel of the board tab (SYS-28).
//!
//! `b42 board` draws a [`BoardView`] (needs you, running, shipped);
//! `b42 steps` draws a [`StepsView`] (both lanes, one line per step). Both
//! views are plain data: [`demo`] fills them with fake data, [`db`] reads
//! Postgres, and the renderers do not know the difference. `b42 plan` draws
//! a [`PlanView`] (U9: epics and their stories); `b42 prs` draws a [`PrsView`] (SYS-33: the
//! open pull requests and the brief of the selected one).

pub mod db;
pub mod demo;
pub mod inbox;
pub mod inbox_render;
pub mod model;
pub mod plan;
pub mod plan_render;
pub mod prs;
pub mod prs_render;
pub mod render;
pub mod steps;
pub mod steps_render;
pub mod tui;

pub use model::{BoardView, NeedsYou, Running, Shipped, View};
pub use plan::PlanView;
pub use prs::PrsView;
pub use steps::StepsView;
