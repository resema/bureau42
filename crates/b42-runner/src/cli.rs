//! `b42 step run`: a manual step run, wired to Docker and the Keychain.

use crate::runner::{RunRequest, default_runs_dir, run_step};
use crate::runtime::{DockerCli, Keychain};
use crate::spec::{DEFAULT_BUDGET_TOKENS, Step, StepSpec};
use anyhow::{Context, Result};
use b42_agent::AgentCli;
use std::path::PathBuf;
use std::time::Duration;

#[derive(clap::Args)]
pub struct StepRunArgs {
    #[arg(long)]
    pub bug: i64,
    #[arg(long)]
    pub step: Step,
    /// Where to clone from (depth 1; a local path needs a file:// URL)
    #[arg(long)]
    pub repo_url: String,
    #[arg(long, default_value = "main")]
    pub base: String,
    #[arg(long)]
    pub prompt_file: PathBuf,
    /// Directory whose files become the context pack at /context
    #[arg(long)]
    pub pack_dir: PathBuf,
    #[arg(long, default_value_t = DEFAULT_BUDGET_TOKENS)]
    pub budget_tokens: u64,
    /// Agent CLI to run the step with; default: the `[agent]` config of $B42_CONFIG
    // The values are not listed in the help: it names no model, and `claude` reads as one.
    #[arg(long, hide_possible_values = true, value_parser = clap::builder::PossibleValuesParser::new(b42_store::agent_choice::AGENTS))]
    pub agent: Option<String>,
    /// Default: the `[agent]` config of $B42_CONFIG, else the agent's own
    #[arg(long)]
    pub model: Option<String>,
    /// Default: the `[agent]` config of $B42_CONFIG, else the agent's own
    #[arg(long)]
    pub effort: Option<String>,
    #[arg(long, default_value = "b42-agent:dev")]
    pub image: String,
    /// Wall timeout in seconds
    #[arg(long, default_value_t = 1200)]
    pub timeout_s: u64,
}

fn read_pack(dir: &std::path::Path) -> Result<std::collections::BTreeMap<String, String>> {
    let mut pack = std::collections::BTreeMap::new();
    for e in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let e = e?;
        if e.file_type()?.is_file() {
            let name = e.file_name().to_string_lossy().into_owned();
            pack.insert(name, std::fs::read_to_string(e.path())?);
        }
    }
    Ok(pack)
}

/// Run the step; returns the process exit code: 0 succeeded, 1 failed, 3 refused (SYS-9).
pub async fn run(args: StepRunArgs, agent: &dyn AgentCli) -> Result<i32> {
    let mut spec = StepSpec::new(
        args.step,
        args.bug,
        std::fs::read_to_string(&args.prompt_file)
            .with_context(|| format!("cannot read {}", args.prompt_file.display()))?,
    );
    spec.model = args.model.unwrap_or_default();
    spec.effort = args.effort.unwrap_or_default();
    spec.budget_tokens = args.budget_tokens;
    spec.wall_timeout = Duration::from_secs(args.timeout_s);
    spec.pack = read_pack(&args.pack_dir)?;
    let req = RunRequest {
        spec,
        repo_url: args.repo_url,
        base_branch: args.base,
        merge_branch: None,
        image: args.image,
        runs_dir: default_runs_dir(),
    };
    let pool = b42_store::connect_from_env().await?;
    match run_step(
        &pool,
        &DockerCli,
        &Keychain::new(&agent.credential()),
        agent,
        &req,
    )
    .await
    {
        Ok(o) => {
            if !o.agent_stderr.trim().is_empty() && o.status != "succeeded" {
                eprintln!("agent stderr: {}", o.agent_stderr.trim());
            }
            println!(
                "run {} {}{} commits={} tokens={} plan_usage={:.3} wall_s={:.1}",
                o.run_id,
                o.status,
                o.exit_reason.map_or(String::new(), |r| format!(" ({r})")),
                o.commits.len(),
                o.usage.total_tokens(),
                o.usage.plan_usage,
                o.wall_s
            );
            Ok(i32::from(o.status != "succeeded"))
        }
        Err(e) if e.downcast_ref::<crate::RunnerError>().is_some() => {
            eprintln!("b42: {e}");
            Ok(3)
        }
        Err(e) => Err(e),
    }
}
