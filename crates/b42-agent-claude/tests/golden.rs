//! S1 of the agent seam: what the Claude adapter launches is byte-identical to what `main`
//! produced before the move (argv, files in the run's home, hook and status line scripts).
//! The fixtures in `tests/fixtures/golden/` were captured from `b42-runner` at 0d41083, before
//! the code moved. Kept until S1 is merged; the contract suite (S2) takes over.

use b42_agent::{AgentCli, Launch, RunMode, SessionRef, StepRequest};
use b42_agent_claude::{ClaudeAgent, launch};
use std::path::Path;

const PROMPT: &str = "Fix the bug.\nSecond line with \"quotes\" and $VAR and 'single'.";
const SESSION: &str = "11111111-2222-3333-4444-555555555555";

fn golden(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/golden")
        .join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn argv(name: &str) -> Vec<String> {
    serde_json::from_str(&golden(name)).unwrap()
}

/// The fixtures were captured with the old home; the agent's home is `/home/agent` now.
fn at_agent_home(text: &str) -> String {
    text.replace("/home/claude", "/home/agent")
}

/// Every `/home/...` path in `text` is in `/home/agent`.
fn assert_names_only_agent_home(what: &str, text: &str) {
    for (at, _) in text.match_indices("/home/") {
        let user: String = text[at + "/home/".len()..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        assert_eq!(user, "agent", "{what} names /home/{user}: {text}");
    }
}

/// The contents of every file under `dir`.
fn files(dir: &Path, out: &mut Vec<(String, String)>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push((
                p.display().to_string(),
                std::fs::read_to_string(&p).unwrap(),
            ));
        }
    }
}

#[test]
fn agent_user_agent_home_is_home_agent() {
    assert_eq!(b42_agent::AGENT_HOME, "/home/agent");
}

#[test]
fn agent_user_the_launch_files_and_commands_name_only_home_agent() {
    for mode in [RunMode::Headless, RunMode::Interactive] {
        let l = launch("m", "e", mode);
        let command = l.command.join("\n");
        assert_names_only_agent_home("the command", &command);
        let home = tempfile::tempdir().unwrap();
        l.install(home.path()).unwrap();
        let mut installed = Vec::new();
        files(home.path(), &mut installed);
        for (path, text) in &installed {
            assert_names_only_agent_home(path, text);
        }
        if mode == RunMode::Interactive {
            assert!(command.contains("sh /home/agent/.b42/permission-hook.sh"));
            assert!(command.contains("sh /home/agent/.b42/statusline.sh"));
            let read = |rel: &str| std::fs::read_to_string(home.path().join(rel)).unwrap();
            assert!(read(".b42/permission-hook.sh").contains("/home/agent/.b42/permission"));
            assert!(read(".b42/statusline.sh").contains("/home/agent/.b42"));
        }
    }
}

fn launch(model: &str, effort: &str, mode: RunMode) -> Launch {
    let req = StepRequest {
        prompt: PROMPT.into(),
        model: model.into(),
        effort: effort.into(),
        session: Some(SessionRef(SESSION.into())),
    };
    ClaudeAgent.launch(&req, mode).unwrap()
}

/// `d|f <path> <exec bits>` per entry, sorted, as the capture wrote it.
fn tree(base: &Path, dir: &Path, out: &mut String) {
    use std::os::unix::fs::PermissionsExt;
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for e in entries {
        let m = std::fs::metadata(&e).unwrap();
        out.push_str(&format!(
            "{} {} {:o}\n",
            if m.is_dir() { "d" } else { "f" },
            e.strip_prefix(base).unwrap().display(),
            m.permissions().mode() & 0o111
        ));
        if m.is_dir() {
            tree(base, &e, out);
        }
    }
}

#[test]
fn the_headless_argv_is_what_main_produced() {
    let l = launch("claude-sonnet-5-5", "medium", RunMode::Headless);
    assert_eq!(l.command, argv("headless.argv.json"));
}

#[test]
fn the_interactive_argv_is_what_main_produced() {
    let l = launch("claude-opus-5-5", "high", RunMode::Interactive);
    let want: Vec<String> = argv("interactive.argv.json")
        .iter()
        .map(|a| at_agent_home(a))
        .collect();
    assert_eq!(l.command, want);
}

#[test]
fn an_interactive_launch_needs_a_session_id() {
    let req = StepRequest {
        prompt: "p".into(),
        model: "m".into(),
        effort: "e".into(),
        session: None,
    };
    assert!(ClaudeAgent.launch(&req, RunMode::Interactive).is_err());
}

#[test]
fn the_interactive_home_is_what_main_produced() {
    let l = launch("m", "e", RunMode::Interactive);
    let home = tempfile::tempdir().unwrap();
    l.install(home.path()).unwrap();
    let mut t = String::new();
    tree(home.path(), home.path(), &mut t);
    assert_eq!(t, golden("home.tree.txt"));
    let read = |rel: &str| std::fs::read_to_string(home.path().join(rel)).unwrap();
    assert_eq!(read(".claude.json"), golden("claude.json"));
    assert_eq!(
        read(".b42/permission-hook.sh"),
        at_agent_home(&golden("permission-hook.sh"))
    );
    assert_eq!(
        read(".b42/statusline.sh"),
        at_agent_home(&golden("statusline.sh"))
    );
}

#[test]
fn the_headless_home_has_only_the_config() {
    let l = launch("m", "e", RunMode::Headless);
    let home = tempfile::tempdir().unwrap();
    l.install(home.path()).unwrap();
    let mut t = String::new();
    tree(home.path(), home.path(), &mut t);
    assert_eq!(t, "d .claude 111\nf .claude.json 0\n");
    let c = std::fs::read_to_string(home.path().join(".claude.json")).unwrap();
    assert_eq!(c, golden("claude.json"));
}

#[test]
fn allowed_tools_of_the_repository_join_the_interactive_list_only() {
    let tools = ["Bash(cargo:*)".to_string()];
    let mut interactive = launch::claude_interactive_command("p", "m", "medium", "sid");
    ClaudeAgent.allow_tools(&mut interactive, &tools);
    let flag = interactive
        .iter()
        .position(|a| a == "--allowedTools")
        .unwrap();
    assert_eq!(interactive[flag + 1], "Bash(cargo:*)");
    assert_eq!(interactive[flag + 2], "Read");
    let headless = launch::claude_command("p", "m", "medium");
    let mut same = headless.clone();
    ClaudeAgent.allow_tools(&mut same, &tools);
    assert_eq!(same, headless);
}
