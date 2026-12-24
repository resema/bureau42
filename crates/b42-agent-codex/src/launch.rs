//! The `codex exec` command line.

/// `codex exec --json` for one headless step. Flags as `codex exec --help` shows them for
/// 0.180.0 (verified there, not on a run):
///
/// - `--dangerously-bypass-approvals-and-sandbox`: the help says "intended solely for running in
///   environments that are externally sandboxed"; the container is that (Q6 A), as
///   `claude -p --dangerously-skip-permissions` is today.
/// - `--web-search disabled`, `--no-subagents`: no web and no sub-agents, as for Claude.
/// - `--skip-git-repo-check`, `-C /work`: the working root.
///
/// An empty `model` or `effort` leaves the flag out (Codex's own default). The prompt comes last
/// after `--`, so a prompt starting with `-` is not read as a flag. No credential is ever an
/// argument: `CODEX_API_KEY` travels in the container's environment.
pub fn exec_command(prompt: &str, model: &str, effort: &str) -> Vec<String> {
    let mut c: Vec<String> = ["codex", "exec", "--json"].map(String::from).into();
    if !model.is_empty() {
        c.extend(["--model".to_owned(), model.to_owned()]);
    }
    if !effort.is_empty() {
        c.extend(["--effort".to_owned(), effort.to_owned()]);
    }
    for a in [
        "--dangerously-bypass-approvals-and-sandbox",
        "--skip-git-repo-check",
        "--web-search",
        "disabled",
        "--no-subagents",
        "-C",
        "/work",
        "--",
    ] {
        c.push(a.to_owned());
    }
    c.push(prompt.to_owned());
    c
}
