//! The step spec and its input hash (SYS-9).

use crate::runtime::{RunMode, idle_grace_from_env};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::time::Duration;

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20 * 60);
pub const DEFAULT_BUDGET_TOKENS: u64 = 5_000_000;
/// The Check step reads and reports, it writes no code: a smaller budget than the other steps
/// (ADR-0011). ASSUMPTION: the ADR guesses a Check run costs about a third of a Shape run (0.06
/// pu against 0.19 pu); 2 000 000 tokens is that guess with room; measure it on the demo.
pub const CHECK_BUDGET_TOKENS: u64 = 2_000_000;

/// Appended to every prompt: where the context is and what to do with the result.
pub const PROMPT_FOOTER: &str = "\n\nRead every file in /context (/context/*.md) first. \
Do your work in /work. When you are done, commit your result in /work with git. \
Do not push. \
Read files with the Read and Glob tools, never a shell loop. Edit files with Edit or Write, \
never python, sed or a heredoc. Run one simple command per Bash call: no `;`, `&&`, pipes or \
loops.";

/// Appended to the prompt of the Check step instead: it reads, writes one report and commits
/// nothing (ADR-0011).
pub const CHECK_FOOTER: &str = "\n\nRead every file in /context (/context/*.md) first. \
The clone in /work is read-only for you: change no file except `.b42/check.json`, the report \
the prompt describes. Make no commit. Do not push. \
Read files with the Read and Glob tools, never a shell loop. Edit files with Edit or Write, \
never python, sed or a heredoc. Run one simple command per Bash call: no `;`, `&&`, pipes or \
loops.";

/// Appended to the prompt of a story's Test step instead (playbooks/test.md): it commits the
/// failing tests and the handoff, or, when the default branch already covers every acceptance
/// point, commits nothing and writes the satisfied verdict.
pub const TEST_FOOTER: &str = "\n\nRead every file in /context (/context/*.md) first. \
Do your work in /work. When you are done, commit exactly one commit in /work with git: the \
failing tests and the handoff file the prompt names. \
Commit on the current branch; do not create or switch branches (the story branch is created by the push). \
Exception: if every acceptance point of the story is already covered by existing tests on the \
default branch, commit nothing; write `.b42/test.json` with \
`{\"verdict\": \"satisfied\", \"tests\": [\"path/to/test_file.py::test_name\", ...]}` naming those \
tests, and write the handoff file without committing it. \
Do not push. \
Read files with the Read and Glob tools, never a shell loop. Edit files with Edit or Write, \
never python, sed or a heredoc. Run one simple command per Bash call: no `;`, `&&`, pipes or \
loops.";

/// Appended to the prompt of a feature's Accept step instead (playbooks/accept.md): one commit with the
/// acceptance tests and the handoff, nothing else.
pub const ACCEPT_FOOTER: &str = "\n\nRead every file in /context (/context/*.md) first. \
Do your work in /work. When you are done, commit exactly one commit in /work with git: the \
acceptance tests and the handoff file the prompt names, and no other file. \
Do not push. \
Read files with the Read and Glob tools, never a shell loop. Edit files with Edit or Write, \
never python, sed or a heredoc. Run one simple command per Bash call: no `;`, `&&`, pipes or \
loops.";

/// Appended to the prompt of the deciding run of auto mode instead (ADR-0035 point 6): it has
/// no shell, writes one proposal and commits nothing.
pub const DECIDE_FOOTER: &str = "\n\nRead every file in /context (/context/*.md) first. \
The clone in /work is read-only for you: write no file except `/work/.b42/decide.json`, the \
proposal the prompt describes. You cannot run commands. Make no commit.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Reproduce,
    Fix,
    Shape,
    Design,
    Cut,
    Rebase,
    Check,
    /// A story's Test step: ADR-0012.
    Test,
    /// A story's Build step: ADR-0012.
    Build,
    /// A story's Resolve step: ADR-0014.
    Resolve,
    /// A feature.s Accept step: ADR-0017.
    Accept,
    /// The deciding run of auto mode: no bug and no feature, restricted and headless
    /// (ADR-0035 point 6, ADR-0036).
    Decide,
}

impl Step {
    /// Every step.
    pub const ALL: [Step; 12] = [
        Step::Reproduce,
        Step::Fix,
        Step::Shape,
        Step::Design,
        Step::Cut,
        Step::Rebase,
        Step::Check,
        Step::Test,
        Step::Build,
        Step::Resolve,
        Step::Accept,
        Step::Decide,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Step::Reproduce => "reproduce",
            Step::Fix => "fix",
            Step::Shape => "shape",
            Step::Design => "design",
            Step::Cut => "cut",
            Step::Rebase => "rebase",
            Step::Check => "check",
            Step::Test => "test",
            Step::Build => "build",
            Step::Resolve => "resolve",
            Step::Accept => "accept",
            Step::Decide => "decide",
        }
    }
}

impl std::str::FromStr for Step {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "reproduce" => Ok(Step::Reproduce),
            "fix" => Ok(Step::Fix),
            "shape" => Ok(Step::Shape),
            "design" => Ok(Step::Design),
            "cut" => Ok(Step::Cut),
            "rebase" => Ok(Step::Rebase),
            "check" => Ok(Step::Check),
            "test" => Ok(Step::Test),
            "build" => Ok(Step::Build),
            "resolve" => Ok(Step::Resolve),
            "accept" => Ok(Step::Accept),
            "decide" => Ok(Step::Decide),
            other => Err(format!(
                "unknown step '{other}' (reproduce|fix|shape|design|cut|rebase|check|test|build|resolve|accept|decide)"
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub struct StepSpec {
    pub step: Step,
    pub bug_id: i64,
    /// Set for a feature's step (Shape, Design, Cut, Rebase, Check): the run belongs to this feature and
    /// `bug_id` is not used.
    pub feature_id: Option<i64>,
    /// Set for a story's step (Test, Build, Resolve): the story within `feature_id`. Runs of
    /// different stories of one feature do not share typed text.
    pub story_id: Option<String>,
    /// Empty: `run_step` takes the adapter's default. The same for `effort`.
    pub model: String,
    pub effort: String,
    /// Stop the container when input + output + cache read + cache write exceed this.
    pub budget_tokens: u64,
    pub wall_timeout: Duration,
    pub prompt: String,
    /// Context pack: file name -> content, mounted read-only at /context.
    pub pack: BTreeMap<String, String>,
    /// Headless (`claude -p`) or interactive (ADR-0009); not part of the input hash.
    pub mode: RunMode,
    /// Interactive: how long after the last turn ended, with no new session line, the run is over.
    pub idle_grace: Duration,
    /// The repository's `allow` of `bureau42.toml`.
    pub allow: Vec<String>,
}

impl StepSpec {
    pub fn new(step: Step, bug_id: i64, prompt: impl Into<String>) -> Self {
        StepSpec {
            step,
            bug_id,
            feature_id: None,
            story_id: None,
            model: String::new(),
            effort: String::new(),
            budget_tokens: DEFAULT_BUDGET_TOKENS,
            wall_timeout: DEFAULT_TIMEOUT,
            prompt: prompt.into(),
            pack: BTreeMap::new(),
            mode: RunMode::from_env(),
            idle_grace: idle_grace_from_env(),
            allow: Vec::new(),
        }
    }

    /// A step of feature `feature_id`.
    pub fn for_feature(step: Step, feature_id: i64, prompt: impl Into<String>) -> Self {
        StepSpec {
            feature_id: Some(feature_id),
            ..StepSpec::new(step, 0, prompt)
        }
    }

    /// The prompt the agent receives.
    pub fn full_prompt(&self) -> String {
        let footer = match self.step {
            Step::Check => CHECK_FOOTER,
            Step::Test => TEST_FOOTER,
            Step::Accept => ACCEPT_FOOTER,
            Step::Decide => DECIDE_FOOTER,
            _ => PROMPT_FOOTER,
        };
        format!("{}{}", self.prompt, footer)
    }

    /// SYS-9: sha256 over model, effort, prompt, pack files (sorted by name) and base sha.
    pub fn input_hash(&self, base_sha: &str) -> String {
        let mut h = Sha256::new();
        let mut field = |bytes: &[u8]| {
            h.update((bytes.len() as u64).to_le_bytes());
            h.update(bytes);
        };
        field(self.model.as_bytes());
        field(self.effort.as_bytes());
        field(self.full_prompt().as_bytes());
        for (name, content) in &self.pack {
            field(name.as_bytes());
            field(content.as_bytes());
        }
        field(base_sha.as_bytes());
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

impl StepSpec {
    /// The same step as a bug lane's run: it takes a bug slot (ADR-0083).
    pub fn taking_bug_slot(self) -> Self {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn footer_of(step: Step) -> String {
        let spec = StepSpec::new(step, 1, "P");
        spec.full_prompt()["P".len()..].to_string()
    }

    #[test]
    fn story_test_footer_names_the_satisfied_verdict() {
        let f = footer_of(Step::Test);
        assert!(f.contains("satisfied"));
        assert!(f.contains(".b42/test.json"));
        assert!(f.contains("commit nothing"));
        assert!(f.contains("commit exactly one commit"));
        assert!(f.contains("Do not push"));
    }

    #[test]
    fn accept_footer_asks_for_one_commit_of_tests_and_handoff() {
        let f = footer_of(Step::Accept);
        assert_eq!(f, ACCEPT_FOOTER);
        assert!(f.contains("commit exactly one commit"));
        assert!(f.contains("no other file"));
        assert!(f.contains("Do not push"));
        assert_eq!("accept".parse::<Step>().unwrap(), Step::Accept);
    }

    #[test]
    fn other_steps_keep_their_footer() {
        assert_eq!(footer_of(Step::Build), PROMPT_FOOTER);
        assert_eq!(footer_of(Step::Reproduce), PROMPT_FOOTER);
        assert_eq!(footer_of(Step::Check), CHECK_FOOTER);
        assert!(!PROMPT_FOOTER.contains("satisfied"));
    }
}
