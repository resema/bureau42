//! The golden command line of the deciding run (ADR-0035 point 6).

use b42_agent::{AgentCli, StepRequest};
use b42_agent_claude::ClaudeAgent;

#[test]
fn the_deciding_run_has_its_golden_restricted_command_line() {
    let req = StepRequest {
        prompt: "Fix the bug.\nSecond line with \"quotes\" and $VAR and 'single'.".into(),
        model: "claude-sonnet-5-5".into(),
        effort: "medium".into(),
        session: None,
    };
    let l = ClaudeAgent.restricted_launch(&req).unwrap();
    let golden: Vec<String> =
        serde_json::from_str(include_str!("fixtures/golden/decide.argv.json")).unwrap();
    assert_eq!(l.command, golden);
    // The home is empty of settings: only the CLI's config, no hook and no script.
    let files: Vec<_> = l.files.iter().map(|f| f.rel.to_str().unwrap()).collect();
    assert_eq!(files, [".claude.json"]);
}
