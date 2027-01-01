//! The bureau42 panel and the steps panel of the board tab (SYS-28).
//!
//! `b42 board` draws a [`BoardView`] (needs you, running, shipped);
//! `b42 steps` draws a [`StepsView`] (both lanes, one line per step). Both
//! views are plain data: [`demo`] fills them with fake data, [`db`] reads
//! Postgres, and the renderers do not know the difference. `b42 plan` draws
//! a [`PlanView`] (U9: features and their stories); `b42 prs` draws a [`PrsView`] (SYS-33: the
//! open pull requests and the brief of the selected one). `b42 cost` draws a [`CostView`]
//! (SYS-45: what the step runs cost, the plan window, one row per container); `b42 db` draws a
//! [`DbView`] (SYS-45: the database, what to watch, the tables). `b42 cost --line` prints the
//! one line for the runs tab.

pub mod auto;
pub mod cost;
pub mod cost_render;
pub mod db;
pub mod dbpane;
pub mod dbpane_render;
pub mod demo;
pub mod feature;
pub mod feature_render;
pub mod inbox;
pub mod inbox_render;
pub mod link;
pub mod model;
pub mod plan;
pub mod plan_render;
pub mod prs;
pub mod prs_render;
pub mod render;
pub mod selected_render;
pub mod steps;
pub mod steps_render;
pub mod tui;

pub use cost::CostView;
pub use dbpane::DbView;
pub use feature::FeatureView;
pub use model::{BoardView, NeedsYou, Running, Shipped, View};
pub use plan::PlanView;
pub use prs::PrsView;
pub use steps::StepsView;
