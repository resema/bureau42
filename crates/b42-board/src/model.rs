//! The data the Board screen shows. No database types: a reader fills it.

/// One screen's worth of data.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoardView {
    pub needs_you: Vec<NeedsYou>,
    pub running: Vec<Running>,
    pub shipped_today: Vec<Shipped>,
    /// Total cost of today's shipped items, in pu.
    pub shipped_cost_pu: f64,
    pub daemon: DaemonStatus,
}

/// An Inbox item that waits for the owner.
#[derive(Debug, Clone, PartialEq)]
pub struct NeedsYou {
    /// What it is about, e.g. `demo#16`.
    pub subject: String,
    /// The Inbox kind, e.g. `exception`, `intent`.
    pub kind: String,
    pub title: String,
    /// The answers offered, shown as `[option]`.
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    /// An agent step is running.
    Active,
    /// Waiting for something outside (CI, a merge).
    Waiting,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Running {
    pub subject: String,
    /// The step or phase, e.g. `fixing`, `red`, `Shape`.
    pub phase: String,
    pub state: RunState,
    pub run_id: Option<i64>,
    /// Elapsed seconds of the current run.
    pub elapsed_secs: Option<u32>,
    pub cost_pu: Option<f64>,
    /// Free text, e.g. what it waits for.
    pub note: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shipped {
    pub subject: String,
    pub title: String,
    /// Minutes from start to merge.
    pub minutes: f64,
    pub pr: u64,
    pub commit: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DaemonStatus {
    pub alive: bool,
    /// Wall-clock time of the last pass, `HH:MM:SS`.
    pub last_pass: String,
    pub last_result: String,
}
