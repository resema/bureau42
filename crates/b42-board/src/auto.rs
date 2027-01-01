//! Auto mode on the board (F179 story `board`).

use crate::model::App;
use std::time::Duration;

/// What the auto mode keys of the board write through: the same functions as `b42 auto`. An
/// error is shown on the board.
pub trait AutoWriter {
    /// Switch on for `lasting` from now.
    fn on(&mut self, lasting: Duration) -> anyhow::Result<()>;
    /// Switch off.
    fn off(&mut self) -> anyhow::Result<()>;
    /// Keep decision `number`.
    fn keep(&mut self, number: i64) -> anyhow::Result<()>;
    /// Ask to undo decision `number`.
    fn undo(&mut self, number: i64) -> anyhow::Result<()>;
}

impl App {
    /// A panel whose auto mode keys write through `writer`; without one nothing is stored.
    pub fn with_auto_writer(self, writer: Box<dyn AutoWriter>) -> App {
        todo!()
    }
}
