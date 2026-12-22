//! Prompts and context packs of the two steps. They hold the issue, the test
//! command and the failure output, and nothing from bureau42 itself.

use crate::policy::Policy;
use crate::ports::Issue;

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

/// Prompt and pack of the reproduce step. `input` is the reason an earlier
/// attempt was rejected, if any.
pub fn reproduce(
    issue: &Issue,
    policy: &Policy,
    input: Option<&str>,
) -> (String, Vec<(String, String)>) {
    let mut p = format!(
        "{}\n\nTest command: {}\nTest paths: {}\n\nWrite the smallest failing test(s) that show this bug under the test paths. Change nothing else. Commit with message `Reproduce #{}: {}`. Do not fix the bug.\n",
        issue_block(issue),
        policy.test_command,
        policy.test_paths.join(", "),
        issue.number,
        issue.title
    );
    let mut pack = vec![("issue.md".to_string(), issue_block(issue))];
    if let Some(i) = input {
        p.push_str(&format!(
            "\nYour previous attempt was rejected:\n{}\nTry again.\n",
            tail(i)
        ));
        pack.push(("previous-attempt.txt".into(), tail(i)));
    }
    (p, pack)
}

/// Prompt and pack of the fix step. `failing` are the red test ids, `output`
/// the latest CI failure output.
pub fn fix(
    issue: &Issue,
    policy: &Policy,
    failing: &[String],
    output: &str,
) -> (String, Vec<(String, String)>) {
    let ids = failing.join("\n");
    let out = tail(output);
    let p = format!(
        "{}\n\nTest command: {}\n\nFailing tests:\n{}\n\nCI failure output (last {} lines at most):\n{}\n\nMake these tests pass without changing any test file. Commit with message `Fix #{}: {}`.\n",
        issue_block(issue),
        policy.test_command,
        ids,
        MAX_LOG_LINES,
        out,
        issue.number,
        issue.title
    );
    let pack = vec![
        ("issue.md".to_string(), issue_block(issue)),
        ("failing-tests.txt".to_string(), ids),
        ("ci-output.txt".to_string(), out),
    ];
    (p, pack)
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
        let (p, pack) = reproduce(&issue(), &pol, None);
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
        let (p, _) = fix(&issue(), &pol, &["tests/t.py::test_a".into()], &log);
        assert!(p.contains("line 300") && p.contains("line 101"));
        assert!(!p.contains("line 100\n"));
        assert!(p.contains("tests/t.py::test_a"));
        assert!(p.contains("without changing any test file"));
        assert!(p.contains("`Fix #12: Discount rounds wrongly`"));
    }
}
