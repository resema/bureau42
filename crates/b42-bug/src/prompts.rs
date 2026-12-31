//! Prompts and context packs of the two steps. They hold the issue, the test
//! command and the failure output, and nothing from bureau42 itself.

use crate::playbook;
use crate::policy::{self, Policy};
use crate::ports::Issue;
use b42_inbox::{Author, author_words};

const MAX_LOG_LINES: usize = 200;

/// The last `MAX_LOG_LINES` lines of `text`.
pub fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.len().saturating_sub(MAX_LOG_LINES);
    lines[from..].join("\n")
}

fn issue_block(issue: &Issue) -> String {
    format!(
        "Bug #{}: {}\n\n{}",
        issue.number,
        issue.title,
        issue.body.trim()
    )
}

/// Prompt and pack of the reproduce step (`playbooks/reproduce.md`). `input`
/// is the reason an earlier attempt was rejected, if any.
pub fn reproduce(
    issue: &Issue,
    policy: &Policy,
    input: Option<&str>,
    handoff: &str,
) -> (String, Vec<(String, String)>) {
    let block = issue_block(issue);
    let test_paths = policy.test_paths.join(", ");
    let n = issue.number.to_string();
    let mut vars = vec![
        ("issue", block.as_str()),
        ("test", policy.test_command.as_str()),
        ("test_paths", test_paths.as_str()),
        ("n", n.as_str()),
        ("title", issue.title.as_str()),
        ("handoff", handoff),
    ];
    let mut pack = vec![("issue.md".to_string(), block.clone())];
    let prev = input.map(tail);
    if let Some(t) = &prev {
        vars.push(("previous_attempt", t.as_str()));
        pack.push(("previous-attempt.txt".into(), t.clone()));
    }
    let mut p = playbook::render(
        playbook::section(playbook::REPRODUCE, "prompt").expect("reproduce playbook"),
        &vars,
    )
    .expect("reproduce playbook renders");
    if prev.is_some() {
        p.push_str(
            &playbook::render(
                playbook::section(playbook::REPRODUCE, "retry").expect("reproduce playbook"),
                &vars,
            )
            .expect("reproduce playbook renders"),
        );
    }
    (p, pack)
}

/// Prompt and pack of the Reproduce run that makes approved test changes (bug #366): the
/// approved `questions`, the `files` they name and the latest `output`.
pub fn test_change(
    issue: &Issue,
    policy: &Policy,
    questions: &[String],
    files: &[String],
    output: &str,
    handoff: &str,
) -> (String, Vec<(String, String)>) {
    let block = issue_block(issue);
    let out = tail(output);
    let n = issue.number.to_string();
    let p = playbook::render(
        playbook::section(playbook::REPRODUCE, "test_change").expect("reproduce playbook"),
        &[
            ("issue", &block),
            ("test", &policy.test_command),
            ("changes", &questions.join("\n")),
            ("files", &files.join(", ")),
            ("output", &out),
            ("n", &n),
            ("title", &issue.title),
            ("handoff", handoff),
        ],
    )
    .expect("reproduce playbook renders");
    let pack = vec![
        ("issue.md".to_string(), block),
        ("previous-output.txt".to_string(), out),
    ];
    (p, pack)
}

/// Prompt and pack of the fix step (`playbooks/fix.md`). `failing` are the
/// red test ids, `output` the latest CI failure output.
pub fn fix(
    issue: &Issue,
    policy: &Policy,
    failing: &[String],
    output: &str,
    handoff: &str,
) -> (String, Vec<(String, String)>) {
    let ids = failing.join("\n");
    let out = tail(output);
    let block = issue_block(issue);
    let n = issue.number.to_string();
    let max = MAX_LOG_LINES.to_string();
    let p = playbook::render(
        playbook::section(playbook::FIX, "prompt").expect("fix playbook"),
        &[
            ("issue", &block),
            ("test", &policy.test_command),
            ("failing_tests", &ids),
            ("max_lines", &max),
            ("ci_output", &out),
            ("n", &n),
            ("title", &issue.title),
            ("handoff", handoff),
        ],
    )
    .expect("fix playbook renders");
    let pack = vec![
        ("issue.md".to_string(), block),
        ("failing-tests.txt".to_string(), ids),
        ("ci-output.txt".to_string(), out),
    ];
    (p, pack)
}

/// Prompt and pack of the Fix step that merges the default branch into the bug branch
/// (`playbooks/fix.md`, section `merge`). `failure` is why it is needed.
pub fn merge(
    issue: &Issue,
    policy: &Policy,
    default_branch: &str,
    failure: &str,
    handoff: &str,
) -> (String, Vec<(String, String)>) {
    let block = issue_block(issue);
    let out = tail(failure);
    let n = issue.number.to_string();
    let p = playbook::render(
        playbook::section(playbook::FIX, "merge").expect("fix playbook"),
        &[
            ("issue", &block),
            ("test", &policy.test_command),
            ("failure", &out),
            ("n", &n),
            ("default_branch", default_branch),
            ("handoff", handoff),
        ],
    )
    .expect("fix playbook renders");
    let pack = vec![
        ("issue.md".to_string(), block),
        ("failure.txt".to_string(), out),
    ];
    (p, pack)
}

/// Is `note` one the merge queue names as bureau42's (F179)? It starts with the words of
/// [`author_words`], whatever the decision number.
pub fn by_bureau42(note: &str) -> bool {
    let words = author_words(Author::Bureau42 {
        decision: 0,
        kept: false,
    });
    let name = words.split(", decision").next().unwrap_or(&words);
    note.starts_with(name)
}

/// What the fix prompt adds after a send-back (SYS-62): the note, and, when it asks for a test,
/// what of the rule against changing test files it lifts. bureau42's note is not put in the
/// owner's mouth.
pub fn send_back(note: &str, repro_files: &[String]) -> String {
    let note = tail(note);
    let files = repro_files.join(", ");
    let render = |s: &str| {
        playbook::render(
            playbook::section(playbook::FIX, s).expect("fix playbook"),
            &[("note", &note), ("repro_files", &files)],
        )
        .expect("fix playbook renders")
    };
    let mut out = if by_bureau42(&note) {
        format!("\nThe pull request was sent back. {note}\n")
    } else {
        render("send_back")
    };
    if policy::asks_for_test(&note) {
        out.push_str(&render("send_back_test"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue() -> Issue {
        Issue {
            number: 12,
            title: "Discount rounds wrongly".into(),
            body: "A 100% discount gives -0.00.".into(),
        }
    }

    #[test]
    fn sys2_reproduce_prompt_has_issue_command_and_rules() {
        let pol = Policy::from_toml(Some("test = \"uv run pytest\"")).unwrap();
        let (p, pack) = reproduce(&issue(), &pol, None, "docs/bugs/12/handoffs/reproduce.md");
        assert!(p.contains("Discount rounds wrongly") && p.contains("gives -0.00"));
        assert!(p.contains("uv run pytest") && p.contains("tests/**"));
        assert!(p.contains("`Reproduce #12: Discount rounds wrongly`"));
        assert!(p.contains("Do not fix the bug"));
        assert_eq!(pack.len(), 1);
    }

    #[test]
    fn sys4_fix_prompt_truncates_output_to_last_200_lines() {
        let log: String = (1..=300).map(|i| format!("line {i}\n")).collect();
        let pol = Policy::from_toml(None).unwrap();
        let (p, _) = fix(&issue(), &pol, &["tests/t.py::test_a".into()], &log, "h.md");
        assert!(p.contains("line 300") && p.contains("line 101"));
        assert!(!p.contains("line 100\n"));
        assert!(p.contains("tests/t.py::test_a"));
        assert!(p.contains("without changing any test file"));
        assert!(p.contains("`Fix #12: Discount rounds wrongly`"));
    }

    #[test]
    fn prompts_are_the_playbook_text_and_name_the_handoff() {
        let pol = Policy::from_toml(Some("test = \"uv run pytest\"")).unwrap();
        let i = issue();
        let block = format!("Bug #12: {}\n\n{}", i.title, i.body.trim());
        let h = "docs/bugs/12/handoffs/reproduce.md";
        let (p, _) = reproduce(&i, &pol, Some("nope"), h);
        assert!(p.starts_with(&format!(
            "{block}\n\nTest command: uv run pytest\nTest paths: {}\n\nWrite the smallest failing test(s)",
            pol.test_paths.join(", ")
        )));
        // SYS-32: the handoff and its four sections are a required output.
        assert!(p.contains(&format!("write `{h}`")), "{p}");
        for s in ["## State", "## Assumptions", "## Owner answers", "## Next"] {
            assert!(p.contains(s), "{s}");
        }
        assert!(p.ends_with("Your previous attempt was rejected:\nnope\nTry again.\n"));
        let h = "docs/bugs/12/handoffs/fix.md";
        let (p, _) = fix(&i, &pol, &["a".into(), "b".into()], "out", h);
        assert!(p.starts_with(&format!(
            "{block}\n\nTest command: uv run pytest\n\nFailing tests:\na\nb\n\nCI failure output (last 200 lines at most):\nout\n\nMake these tests pass without changing any test file."
        )));
        assert!(
            p.contains(&format!("write `{h}`")) && p.contains("`Fix #12: Discount rounds wrongly`")
        );
    }
}
