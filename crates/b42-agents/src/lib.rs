//! Which agent CLI runs which step: the `[agent]` table of the host's settings file (Q4 A of the
//! design, `docs/design/codex-cli-adapter.md` §4) and the one place that maps a name to an
//! adapter. The known names: `claude`, `codex` (design `docs/design/codex-cli-adapter.md`) and
//! `kimi` (F367, design `docs/design/kimi-cli-adapter.md`).
//!
//! ```toml
//! [agent]
//! default = "claude"          # absent table or file: claude
//!
//! [agent.steps.test]          # per step; absent means the default agent
//! agent = "codex"
//! model = "..."               # absent: the adapter's default
//! effort = "medium"
//! ```
//!
//! These are the daemon's own settings, for every repository: they are in the file
//! `$B42_CONFIG` names, else in `~/.config/bureau42/config.toml`, the same file as
//! `b42_store::settings` reads (#189). A `bureau42.toml` found in the working directory, which is
//! a repository's policy, is never read (G5).
//! ASSUMPTION: the key names are the design's (also `ASSUMPTION` there). An unknown key in
//! `[agent]` is an error. Other keys at the top of the file are ignored here; the settings
//! refuse the ones that nobody knows.

use anyhow::{Context, Result, bail};
use b42_agent::AgentCli;
use b42_runner::Step;
use b42_store::settings::Login;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

pub const CONFIG_ENV: &str = "B42_CONFIG";
pub const DEFAULT_AGENT: &str = "claude";
/// The CLIs there is an adapter for, the ones a feature, story or bug can choose (F407).
pub use b42_store::agent_choice::AGENTS;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
struct File {
    #[serde(default)]
    agent: AgentTable,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentTable {
    pub default: String,
    pub steps: BTreeMap<String, StepChoice>,
    pub login: BTreeMap<String, Login>,
}

impl Default for AgentTable {
    fn default() -> Self {
        AgentTable {
            default: DEFAULT_AGENT.into(),
            steps: BTreeMap::new(),
            login: BTreeMap::new(),
        }
    }
}

/// One step's override; each part is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepChoice {
    pub agent: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
}

impl AgentTable {
    /// The `[agent]` table of a config text; no table means the defaults.
    pub fn parse(text: &str) -> Result<AgentTable> {
        Ok(toml::from_str::<File>(text)
            .context("the config is not valid")?
            .agent)
    }

    /// The table of the settings file (see [`config_file`]); no file means the defaults (Claude).
    pub fn load() -> Result<AgentTable> {
        AgentTable::load_from(config_file())
    }

    fn load_from(path: Option<PathBuf>) -> Result<AgentTable> {
        let Some(path) = path else {
            return Ok(AgentTable::default());
        };
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        AgentTable::parse(&text).with_context(|| format!("in {}", path.display()))
    }
}

/// The file `$B42_CONFIG` names, else `~/.config/bureau42/config.toml` if it is there. A named
/// file that is missing stays in, so that reading it fails. The same rule for the path as in
/// `b42_store::settings::enable`: change both together.
fn config_file() -> Option<PathBuf> {
    let set = |v: &str| std::env::var_os(v).filter(|p| !p.is_empty());
    set(CONFIG_ENV).map(PathBuf::from).or_else(|| {
        set("HOME")
            .map(|h| PathBuf::from(h).join(".config/bureau42/config.toml"))
            .filter(|p| !matches!(p.try_exists(), Ok(false)))
    })
}

/// Every adapter. This is the one list of them; a new CLI is one more line, and its name is its
/// [`AgentCli::id`].
fn adapters() -> Vec<Arc<dyn AgentCli>> {
    vec![
        Arc::new(b42_agent_claude::ClaudeAgent),
        Arc::new(b42_agent_codex::CodexAgent),
        Arc::new(b42_agent_kimi::KimiAgent),
    ]
}

/// The adapter of the agent a run recorded (`step_runs.agent`), whatever the table names now.
/// ASSUMPTION: no record is read as the default agent's, Claude's. The column is not null
/// (migration 0051), which labels the rows from before it as Claude's.
pub fn recorded_agent(recorded: Option<&str>) -> Result<Arc<dyn AgentCli>> {
    let name = recorded.unwrap_or(DEFAULT_AGENT);
    Registry::adapter(name).with_context(|| format!("no adapter for the run's agent {name:?}"))
}

/// What one step runs on.
#[derive(Clone)]
pub struct Route {
    pub agent: Arc<dyn AgentCli>,
    /// `None`: none chosen; the runner takes the adapter's default.
    pub model: Option<String>,
    pub effort: Option<String>,
}

#[derive(Clone)]
pub struct Registry {
    table: AgentTable,
    /// Every known adapter: any of them may be chosen at run time (F407).
    agents: BTreeMap<String, Arc<dyn AgentCli>>,
}

impl Registry {
    /// An unknown agent or step name is an error here, at start, not at run.
    pub fn from_table(table: AgentTable) -> Result<Registry> {
        let named = std::iter::once(&table.default)
            .chain(table.steps.values().filter_map(|s| s.agent.as_ref()));
        for name in named {
            if Registry::adapter(name).is_none() {
                bail!(
                    "unknown agent {name:?} in the config file (known: {})",
                    Registry::names().join(", ")
                );
            }
        }
        let mut agents: BTreeMap<String, Arc<dyn AgentCli>> = adapters()
            .into_iter()
            .map(|a| (a.id().0.to_owned(), a))
            .collect();
        for (name, login) in &table.login {
            let default = Registry::adapter(name)
                .with_context(|| format!("unknown agent {name:?} in [agent.login]"))?;
            let selected = match login {
                Login::Plan { runs, hours } => default.with_plan(runs.get(), hours.get()),
                Login::ApiKey {} => default.capabilities().billed_per_token.then_some(default),
            }
            .with_context(|| format!("unsupported login for agent {name:?}"))?;
            if let Some(agent) = agents.get_mut(name) {
                *agent = selected;
            }
        }
        for step in table.steps.keys() {
            step.parse::<Step>()
                .map_err(|e| anyhow::anyhow!("[agent.steps.{step}] in the config file: {e}"))?;
        }
        Ok(Registry { table, agents })
    }

    /// The registry of the settings file (see [`AgentTable::load`]).
    pub fn from_env() -> Result<Registry> {
        Registry::from_table(AgentTable::load()?)
    }

    /// Every adapter, by name, with the login the table gives it.
    pub fn agents(&self) -> impl Iterator<Item = (&str, &Arc<dyn AgentCli>)> {
        self.agents.iter().map(|(n, a)| (n.as_str(), a))
    }

    pub fn default_agent(&self) -> Arc<dyn AgentCli> {
        self.agents[&self.table.default].clone()
    }

    /// Every step routed to a CLI billed per token, with the model it names (`None`: none).
    pub fn billed_steps(&self) -> impl Iterator<Item = (Step, &'static str, Option<String>)> {
        Step::ALL.into_iter().filter_map(|step| {
            let route = self.route(step.as_str());
            route.agent.capabilities().billed_per_token.then(|| {
                (
                    step,
                    route.agent.id().0,
                    route.model.filter(|m| !m.is_empty()),
                )
            })
        })
    }

    /// Every adapter the config routes a step to, each once, with its login.
    pub fn routed(&self) -> Vec<Arc<dyn AgentCli>> {
        Step::ALL
            .into_iter()
            .map(|step| self.route(step.as_str()).agent)
            .map(|agent| (agent.id().0, agent))
            .collect::<BTreeMap<_, _>>()
            .into_values()
            .collect()
    }

    /// The agent, model and effort the config gives a step (`Step::as_str`).
    pub fn route(&self, step: &str) -> Route {
        self.route_for(step, None)
    }

    /// [`Registry::route`], with the agent chosen for the run's feature, story or bug over the
    /// step's (F407, ADR-0078; `chosen` is one of [`AGENTS`], as the store keeps it). `decide`
    /// is always Claude's (ADR-0035 point 6). A model or effort meant for another agent than
    /// the one that runs is dropped.
    pub fn route_for(&self, step: &str, chosen: Option<&str>) -> Route {
        let mut choice = self.table.steps.get(step).cloned().unwrap_or_default();
        let configured = choice.agent.as_deref().unwrap_or(&self.table.default);
        let name = if step == Step::Decide.as_str() {
            DEFAULT_AGENT
        } else {
            chosen.unwrap_or(configured)
        }
        .to_owned();
        if name != configured {
            choice = StepChoice::default();
        }
        let name = name.as_str();
        let agent = self.agents[name].clone();
        // The default agent's stay `None` here; the runner fills them from the same `defaults`.
        let defaults = (name != DEFAULT_AGENT).then(|| agent.defaults());
        Route {
            agent,
            model: choice.model.or(defaults.map(|d| d.0.to_owned())),
            effort: choice.effort.or(defaults.map(|d| d.1.to_owned())),
        }
    }
}

impl Registry {
    /// The adapter of a name, whether or not a step is routed to it.
    pub fn adapter(name: &str) -> Option<Arc<dyn AgentCli>> {
        adapters().into_iter().find(|a| a.id().0 == name)
    }

    /// The name of every adapter of the list.
    pub fn names() -> Vec<&'static str> {
        adapters().iter().map(|a| a.id().0).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(text: &str) -> Registry {
        Registry::from_table(AgentTable::parse(text).unwrap()).unwrap()
    }

    #[test]
    fn absent_config_is_claude_with_the_runners_defaults() {
        let r = reg("");
        let route = r.route("fix");
        assert_eq!(route.agent.id().0, "claude");
        assert_eq!((route.model, route.effort), (None, None));
        assert_eq!(r.default_agent().id().0, "claude");
        // A file with other keys only is the same.
        assert_eq!(
            reg("test = \"uv run pytest\"\n").route("fix").agent.id().0,
            "claude"
        );
    }

    #[test]
    fn a_step_override_picks_codex_and_the_rest_stays() {
        let r =
            reg("[agent.steps.test]\nagent = \"codex\"\nmodel = \"gpt-x\"\neffort = \"high\"\n");
        let t = r.route("test");
        assert_eq!(t.agent.id().0, "codex");
        assert_eq!(t.model.as_deref(), Some("gpt-x"));
        assert_eq!(t.effort.as_deref(), Some("high"));
        assert_eq!(r.route("build").agent.id().0, "claude");
    }

    #[test]
    fn codex_without_model_gets_its_own_defaults_not_claudes() {
        let r = reg("[agent]\ndefault = \"codex\"\n");
        let route = r.route("fix");
        assert_eq!(route.agent.id().0, "codex");
        assert_eq!(route.model.as_deref(), Some(""));
    }

    #[test]
    fn a_step_runs_on_kimi_with_its_own_defaults() {
        let r = reg("[agent.steps.test]\nagent = \"kimi\"\n");
        let route = r.route("test");
        assert_eq!(route.agent.id().0, "kimi");
        // Empty defaults: the home config's default_model decides, and Kimi has no effort flag.
        assert_eq!(route.model.as_deref(), Some(""));
        assert_eq!(route.effort.as_deref(), Some(""));
        assert_eq!(r.route("build").agent.id().0, "claude");
    }

    #[test]
    fn model_override_on_the_default_agent() {
        let r = reg("[agent.steps.fix]\nmodel = \"claude-opus-5-5\"\n");
        let route = r.route("fix");
        assert_eq!(route.agent.id().0, "claude");
        assert_eq!(route.model.as_deref(), Some("claude-opus-5-5"));
    }

    #[test]
    fn a_recorded_agent_gets_its_own_adapter() {
        let id = |r| recorded_agent(r).map(|a| a.id().0);
        assert_eq!(id(Some("codex")).unwrap(), "codex");
        assert_eq!(id(Some("claude")).unwrap(), "claude");
        assert_eq!(id(None).unwrap(), "claude");
        assert!(id(Some("gemini")).is_err());
    }

    #[test]
    fn decide_cannot_be_routed_away_from_claude() {
        for text in [
            "[agent]\ndefault = \"codex\"\n",
            "[agent.steps.decide]\nagent = \"codex\"\nmodel = \"gpt-x\"\neffort = \"high\"\n",
        ] {
            let route = reg(text).route("decide");
            assert_eq!(route.agent.id().0, "claude", "{text}");
            assert_eq!((route.model, route.effort), (None, None), "{text}");
        }
        let route = reg("[agent.steps.decide]\nmodel = \"claude-opus-5-5\"\n").route("decide");
        assert_eq!(route.model.as_deref(), Some("claude-opus-5-5"));
    }

    #[test]
    fn every_known_adapter_is_built_with_its_login() {
        let r = reg("[agent.login.codex]\nauth = \"plan\"\nruns = 1\nhours = 5\n");
        let names: Vec<_> = r.agents().map(|(n, _)| n.to_owned()).collect();
        assert_eq!(names, AGENTS);
        let codex = r.route_for("fix", Some("codex")).agent;
        assert_eq!(codex.run_window(), Some((1, 5)));
    }

    #[test]
    fn the_chosen_agent_overrides_the_config_and_drops_the_other_agents_model() {
        let r = reg("[agent]\ndefault = \"codex\"\n\
                     [agent.steps.test]\nagent = \"claude\"\nmodel = \"claude-opus-5-5\"\neffort = \"high\"\n\
                     [agent.steps.fix]\nmodel = \"gpt-x\"\n");
        let test = r.route_for("test", Some("kimi"));
        assert_eq!(test.agent.id().0, "kimi");
        assert_eq!(
            (test.model.as_deref(), test.effort.as_deref()),
            (Some(""), Some(""))
        );
        let build = r.route_for("build", Some("claude"));
        assert_eq!(build.agent.id().0, "claude");
        assert_eq!((build.model, build.effort), (None, None));
        // The same agent keeps what the step names, also when it is the default's.
        let fix = r.route_for("fix", Some("codex"));
        assert_eq!(fix.model.as_deref(), Some("gpt-x"));
        let test = r.route_for("test", Some("claude"));
        assert_eq!(test.model.as_deref(), Some("claude-opus-5-5"));
        assert_eq!(test.effort.as_deref(), Some("high"));
    }

    #[test]
    fn decide_stays_claude_whatever_is_chosen() {
        let r = reg("[agent.steps.decide]\nmodel = \"claude-opus-5-5\"\n");
        let route = r.route_for("decide", Some("codex"));
        assert_eq!(route.agent.id().0, "claude");
        assert_eq!(route.model.as_deref(), Some("claude-opus-5-5"));
    }

    #[test]
    fn nothing_chosen_is_the_config() {
        let r = reg("[agent.steps.test]\nagent = \"codex\"\n");
        assert_eq!(r.route_for("test", None).agent.id().0, "codex");
        assert_eq!(r.route_for("build", None).agent.id().0, "claude");
    }

    #[test]
    fn unknown_names_fail_at_start() {
        let bad = |t: &str| Registry::from_table(AgentTable::parse(t).unwrap()).is_err();
        assert!(bad("[agent]\ndefault = \"gemini\"\n"));
        assert!(bad("[agent.steps.fix]\nagent = \"gemini\"\n"));
        assert!(bad("[agent.steps.nonsense]\nagent = \"codex\"\n"));
    }

    #[test]
    fn an_unknown_key_in_the_agent_table_is_an_error_that_names_it() {
        for text in [
            "[agent]\ndefualt = \"codex\"\n",
            "[agent.steps.test]\nagnet = \"codex\"\n",
        ] {
            let e = format!("{:#}", AgentTable::parse(text).unwrap_err());
            assert!(e.contains("defualt") || e.contains("agnet"), "{e}");
        }
    }

    #[test]
    fn only_a_named_file_is_read_and_a_named_missing_one_is_an_error() {
        // Not touching the process env here. Tests run in the crate folder; the repository's
        // own bureau42.toml is not looked for.
        assert_eq!(AgentTable::load_from(None).unwrap(), AgentTable::default());
        assert!(AgentTable::load_from(Some("no-such-file.toml".into())).is_err());
        assert!(AgentTable::parse("[agent\n").is_err());
    }
}
