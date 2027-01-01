//! The seam between the runner and the agent CLI it runs (ADR-0016).
//!
//! The runner knows containers, workspaces, the run loop and the database; it does not know
//! any CLI. An adapter crate implements [`AgentCli`]: how to start the CLI
//! (argv and the files it needs in its home), where its credential comes from, how to read its
//! output into [`AgentEvent`]s, and where an interactive session writes its transcript. The
//! runner takes `&dyn AgentCli`.
//!
//! S1 of the design (`docs/design/codex-cli-adapter.md`): only what the Claude adapter needs to
//! go through the seam. The contract suite and `FakeAgent` (S2) are behind the `testing`
//! feature; further events come with S3.

use anyhow::Result;
use std::fmt;
use std::path::{Path, PathBuf};

/// The agent's `HOME` inside the container; the run's home dir is mounted here.
pub const AGENT_HOME: &str = "/home/agent";

/// The directory, relative to the run's home, where a permission hook leaves its
/// `<n>.request.json` and waits for `<n>.answer`. The protocol is the runner's
/// (`PermissionWatch`); an adapter's hook script speaks it.
pub const PERMISSION_DIR_REL: &str = ".b42/permission";

/// Which CLI: a string in config and in `step_runs.agent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AgentId(pub &'static str);

impl fmt::Display for AgentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// What an adapter can do; the runner asks instead of branching on the CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    /// Can run as a session in the run's pane ([`RunMode::Interactive`]).
    pub interactive: bool,
    /// Interactive runs ask the owner through a hook the runner watches.
    pub permission_prompts: bool,
    /// The CLI can say how much of its plan is used: the adapter has a
    /// [`AgentCli::usage_query`].
    pub usage_readings: bool,
    /// The caller chooses the session id (Claude); otherwise the CLI reports its own.
    pub chooses_session_id: bool,
    /// Its runs are paid per token, so a money budget limits them and not a plan window:
    /// a run asks the budget, not the plan window (ADR-0070, SYS-120).
    pub billed_per_token: bool,
}

/// How a step's session runs (ADR-0009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RunMode {
    /// Non-interactive, machine-readable output on stdout; what CI tests use.
    #[default]
    Headless,
    /// An interactive session attached to the run's pane; the owner can type into it.
    Interactive,
}

impl RunMode {
    /// `$B42_RUN_MODE`: `interactive` or `headless`.
    /// ASSUMPTION: the default stays `headless` until a real interactive run was done.
    pub fn from_env() -> RunMode {
        match std::env::var("B42_RUN_MODE").as_deref() {
            Ok("interactive") => RunMode::Interactive,
            _ => RunMode::Headless,
        }
    }
}

/// An opaque session id the runner stores and the pane attaches with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRef(pub String);

/// What [`AgentCli::transcript`] is given of the session: its id, or `None` when it is not
/// known.
pub type SessionArg<'a> = Option<&'a SessionRef>;

/// What the runner asks of the CLI for one step.
#[derive(Debug, Clone)]
pub struct StepRequest {
    pub prompt: String,
    pub model: String,
    pub effort: String,
    /// Set for an interactive run of an adapter with `chooses_session_id`.
    pub session: Option<SessionRef>,
}

/// A file an adapter needs in the run's home, relative to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeFile {
    pub rel: PathBuf,
    pub content: String,
    /// Written with mode 0755 (hook and status line scripts).
    pub executable: bool,
}

/// Everything the container needs to start the CLI for one step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    /// The command inside the container (no shell).
    pub command: Vec<String>,
    /// Directories to create in the run's home, relative to it.
    pub dirs: Vec<PathBuf>,
    /// Files to place in the run's home. The runner writes them blindly.
    pub files: Vec<HomeFile>,
}

impl Launch {
    /// Create the directories and write the files under `home`.
    pub fn install(&self, home: &Path) -> Result<()> {
        for d in &self.dirs {
            std::fs::create_dir_all(home.join(d))?;
        }
        for f in &self.files {
            let path = home.join(&f.rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, &f.content)?;
            if f.executable {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
            }
        }
        Ok(())
    }
}

/// Where the CLI's credential comes from. It travels in the child's environment, never on a
/// command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CredentialSpec {
    /// The environment variable the container's CLI reads.
    pub env: &'static str,
    /// The macOS Keychain item holding the value.
    pub keychain_item: &'static str,
    /// How the credential is named in an error message (`Claude` token).
    pub label: &'static str,
}

/// Token usage, summed over a run. A decoder emits one per message, already de-duplicated.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    pub turns: u64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    /// All cache writes (5 minute and 1 hour).
    pub cache_write: u64,
    /// The 1 hour part of `cache_write`.
    pub cache_write_1h: u64,
    /// Plan usage with the ADR-0040 weights, unrounded.
    pub plan_usage: f64,
}

impl Usage {
    /// What the budget counts.
    pub fn total_tokens(&self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }

    /// Add a delta from a decoder.
    pub fn add(&mut self, d: &Usage) {
        self.turns += d.turns;
        self.input += d.input;
        self.output += d.output;
        self.cache_read += d.cache_read;
        self.cache_write += d.cache_write;
        self.cache_write_1h += d.cache_write_1h;
        self.plan_usage += d.plan_usage;
    }
}

/// What the runner learns from one output line (stdout of a headless run, a line of the session
/// transcript of an interactive one). Anything else a CLI prints is ignored.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvent {
    /// Usage of one message, a delta.
    Usage(Usage),
    /// The agent finished a turn and waits for input.
    TurnEnded,
    /// Activity after a turn ended: the agent works again.
    TurnResumed,
    /// The agent left a command running in the background; the id is the CLI's. The session is
    /// not over while one runs (#168).
    BackgroundStarted(String),
    /// That command ended or was stopped.
    BackgroundEnded(String),
    /// The owner typed into the session (not the prompt the runner passed).
    UserText(String),
    /// The CLI itself says the plan's usage limit is hit (#159), with the reset time it named;
    /// `None` when that time cannot be read.
    UsageLimit(Option<ResetClock>),
    /// The id the CLI chose for its session, from one that does not take the caller's.
    Session(String),
}

/// A reset time as a CLI names it: a time of day in a named time zone, without a date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResetClock {
    /// 0 to 23.
    pub hour: u32,
    pub minute: u32,
    /// The zone's name, as written (`UTC`, `Europe/Berlin`).
    pub zone: String,
    /// The length of the window the limit is of, when the message says it: the reset cannot
    /// be further away.
    pub window_hours: Option<u32>,
}

/// Stateful, one per run: dedup of repeated usage lives here.
pub trait EventDecoder: Send {
    fn feed(&mut self, line: &str) -> Vec<AgentEvent>;

    /// How the CLI itself said the run failed, from the lines fed so far; `None` when it said
    /// nothing.
    fn failure(&self) -> Option<Failure> {
        None
    }

    /// The tokens of the whole run as the CLI left them in the run's `home`, for a run whose
    /// output does not report them; `None` when it left none. The agent can write there: an
    /// adapter reads it as untrusted.
    fn session_usage(&self, _home: &Path) -> Option<Usage> {
        None
    }
}

/// A run's failure in the CLI's own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub message: String,
    /// A limit of requests over a short time: the same run may succeed a little later (#403).
    pub rate_limited: bool,
}

/// An interactive permission request, as the owner is asked about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionPrompt {
    /// The tool, for the item's body.
    pub tool: String,
    /// `<tool> <command or path>` on one line, clipped.
    pub summary: String,
    /// What the tool is about to do, as text.
    pub detail: String,
}

/// How an adapter asks its CLI on the host for the plan's actual usage: no model turn, no
/// tokens (SYS-38).
#[derive(Debug, Clone)]
pub struct UsageQuery {
    /// The argv, run on the host with standard input closed.
    pub command: Vec<String>,
    /// Reads the command's stdout. Text it does not know is an error, never 0 %.
    pub parse: fn(&str) -> Result<PlanUsage>,
}

/// The plan's usage as the CLI reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanUsage {
    /// The 5 hour window.
    pub five_hour: UsageWindow,
    /// The seven day window, when reported.
    pub seven_day: Option<UsageWindow>,
}

/// One window: used share in percent and when it resets.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageWindow {
    pub pct: f64,
    pub resets: ResetTime,
}

/// A reset time as the CLI prints it: no year, in the named time zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResetTime {
    pub month: u32,
    pub day: u32,
    /// 0 to 23.
    pub hour: u32,
    pub minute: u32,
    pub zone: String,
}

impl ResetTime {
    /// No reset time: a window nothing is used of yet names none.
    pub fn unnamed() -> ResetTime {
        ResetTime {
            month: 0,
            day: 0,
            hour: 0,
            minute: 0,
            zone: String::new(),
        }
    }

    /// Whether the CLI named a time.
    pub fn is_named(&self) -> bool {
        self.month != 0
    }
}

/// One agent CLI. Object safe: no generics, no `async fn`; the runner owns the async loop and
/// calls this with plain data.
pub trait AgentCli: Send + Sync {
    /// Select a subscription instead of the default login. Unsupported by default:
    /// never silently run a requested plan step against a paid API.
    fn with_plan(&self, _runs: u32, _hours: u32) -> Option<std::sync::Arc<dyn AgentCli>> {
        None
    }

    /// Local rolling limit (starts, hours) for plans without a usage stream.
    fn run_window(&self) -> Option<(u32, u32)> {
        None
    }

    /// A fresh login snapshot for this run. None uses the configured token source.
    fn run_login(&self) -> Result<Option<String>> {
        Ok(None)
    }

    fn id(&self) -> AgentId;
    fn capabilities(&self) -> Capabilities;

    /// The model and the effort of a step whose settings name none; empty leaves the choice
    /// to the CLI.
    fn defaults(&self) -> (&'static str, &'static str);

    /// The hosts a run of this CLI has to reach.
    fn api_hosts(&self) -> &'static [&'static str];

    /// Further forms of the login that a push scan looks for, besides the raw value and its
    /// usual encodings. None of them is empty.
    fn login_forms(&self, login: &str) -> Vec<String>;

    /// Let an interactive run use `tools` without asking, besides the adapter's own list. A CLI
    /// without such a list ignores them.
    fn allow_tools(&self, _command: &mut Vec<String>, _tools: &[String]) {}

    /// The argv and home files for one step. An adapter without `interactive` refuses
    /// [`RunMode::Interactive`].
    fn launch(&self, req: &StepRequest, mode: RunMode) -> Result<Launch>;

    /// The restricted command of the deciding run (ADR-0035 point 6). An adapter that has
    /// none refuses.
    fn restricted_launch(&self, _req: &StepRequest) -> Result<Launch> {
        anyhow::bail!(
            "{} has no restricted command for the deciding run",
            self.id()
        )
    }

    /// Whether the first output line of a [`AgentCli::restricted_launch`] run shows that the
    /// CLI kept the restriction: no other tool, and the mode that asks. An adapter that cannot
    /// tell says no.
    fn restricted_start_ok(&self, _first_line: &str) -> bool {
        false
    }

    fn credential(&self) -> CredentialSpec;

    /// A fresh decoder for one run.
    fn decoder(&self) -> Box<dyn EventDecoder>;

    /// Interactive only: the file the CLI writes the session's transcript to, once it exists.
    fn transcript(&self, home: &Path, session: SessionArg<'_>) -> Option<PathBuf>;

    /// Interactive only: the file, relative to the run's home, that holds the CLI's own report
    /// of the plan's usage. `None` when the CLI has none.
    fn plan_reading_file(&self) -> Option<&'static str>;

    /// How to ask the CLI on the host for the plan's actual usage. `None` when it cannot say.
    fn usage_query(&self) -> Option<UsageQuery> {
        None
    }

    /// Interactive only: a permission request file's text as a prompt for the owner.
    fn permission_prompt(&self, request: &str) -> PermissionPrompt;

    /// A transcript line as readable lines for `b42 step follow`.
    fn render_line(&self, line: &str) -> Vec<String>;
}

#[cfg(feature = "testing")]
pub mod contract;
#[cfg(feature = "testing")]
pub mod fake;
