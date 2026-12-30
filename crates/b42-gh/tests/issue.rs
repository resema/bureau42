//! Story 209/s2: one issue is read with its text, author, state and changes.
//!
//! The fake `gh` prints an answer stored in `fixtures/issue/`, shaped as
//! GitHub's GraphQL API answers `repository.issueOrPullRequest`.

use anyhow::Result;
use b42_gh::Gh;
use b42_gh::issue::{Change, Issue, Part, read};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

const REPO: &str = "acme-corp/widget-box";
const NUMBER: i32 = 4711;

/// A `gh` that notes each call, prints `answer` on stdout and `stderr` on
/// stderr, and exits with `code`.
struct Fake {
    dir: tempfile::TempDir,
    gh: Gh,
}

impl Fake {
    fn new(answer: &str, stderr: &str, code: i32) -> Fake {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("answer"), answer).unwrap();
        std::fs::write(dir.path().join("stderr"), stderr).unwrap();
        let bin = dir.path().join("gh");
        let script = format!(
            "#!/bin/sh\necho call >> \"$0.calls\"\nprintf '%s\\n' \"$@\" >> \"$0.args\"\n\
             cat '{0}/answer'\ncat '{0}/stderr' >&2\nexit {code}\n",
            dir.path().display()
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let gh = Gh::with_bin(bin.display().to_string());
        Fake { dir, gh }
    }

    /// A successful call that answers with the stored `name`.
    fn stored(name: &str) -> Fake {
        Fake::new(&fixture(name), "", 0)
    }

    async fn read(&self) -> Result<Issue> {
        read(&self.gh, REPO, NUMBER).await
    }

    fn noted(&self, what: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(what)).unwrap_or_default()
    }
}

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/issue")
        .join(format!("{name}.json"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

async fn read_stored(name: &str) -> Issue {
    Fake::stored(name).read().await.unwrap()
}

fn change(part: Part, at: &str, editor: Option<&str>) -> Change {
    Change {
        part,
        at: at.into(),
        editor: editor.map(String::from),
    }
}

/// The changes by time: the order the reader gives them in is not fixed.
fn by_time(issue: &Issue) -> Vec<Change> {
    let mut changes = issue.changes.clone();
    changes.sort_by(|a, b| a.at.cmp(&b.at));
    changes
}

#[tokio::test]
async fn an_untouched_issue_has_its_text_author_state_and_no_changes() {
    let issue = read_stored("untouched").await;
    assert_eq!(
        issue,
        Issue {
            title: "The export drops the last row".into(),
            body: "<!-- hidden note -->\r\nSteps:\r\n\t1. export  \r\n".into(),
            author: Some("mallory".into()),
            open: true,
            pull_request: false,
            created_at: "2026-12-20T09:15:00Z".into(),
            labels: vec!["bug".into(), "help wanted".into()],
            changes: Vec::new(),
            complete: true,
        }
    );
}

#[tokio::test]
async fn body_edits_are_changes_with_time_and_editor() {
    let issue = read_stored("body_edits").await;
    assert_eq!(issue.body, "The third text.");
    assert_eq!(
        by_time(&issue),
        [
            change(Part::Body, "2026-12-21T07:30:00Z", Some("mallory")),
            change(Part::Body, "2026-12-22T18:00:05Z", Some("octo-owner")),
        ]
    );
    assert!(issue.complete);
}

#[tokio::test]
async fn title_renames_are_changes_with_time_and_editor() {
    let issue = read_stored("title_renames").await;
    assert_eq!(issue.title, "The export drops rows");
    assert_eq!(
        by_time(&issue),
        [
            change(Part::Title, "2026-12-21T10:00:00Z", Some("mallory")),
            change(Part::Title, "2026-12-23T11:00:00Z", Some("octo-owner")),
        ]
    );
    assert!(issue.complete);
}

#[tokio::test]
async fn a_change_by_a_deleted_account_is_kept_as_unnamed() {
    let issue = read_stored("deleted_accounts").await;
    assert_eq!(issue.author, None);
    assert_eq!(
        by_time(&issue),
        [
            change(Part::Body, "2026-12-21T07:30:00Z", None),
            change(Part::Title, "2026-12-22T08:00:00Z", None),
        ]
    );
    assert!(issue.complete);
}

#[tokio::test]
async fn a_cut_off_history_is_said_to_be_incomplete() {
    let issue = read_stored("cut_off_body").await;
    assert!(!issue.complete, "more body edits than were read");
    assert_eq!(
        issue.changes,
        [change(Part::Body, "2026-12-21T07:30:00Z", Some("mallory"))]
    );

    let issue = read_stored("cut_off_renames").await;
    assert!(!issue.complete, "more renames than were read");
    assert_eq!(
        issue.changes,
        [change(Part::Title, "2026-12-21T10:00:00Z", Some("mallory"))]
    );
}

#[tokio::test]
async fn a_pull_request_is_said_to_be_one() {
    let open = read_stored("pull_request").await;
    assert!(open.pull_request);
    assert!(open.open);
    assert_eq!(open.title, "Fix the export");

    let merged = read_stored("merged_pull_request").await;
    assert!(merged.pull_request);
    assert!(!merged.open, "a merged pull request is not open");
}

#[tokio::test]
async fn a_closed_issue_is_not_open() {
    let issue = read_stored("closed").await;
    assert!(!issue.open);
    assert!(!issue.pull_request);
    assert_eq!(issue.title, "Already dealt with");
}

#[tokio::test]
async fn a_missing_issue_is_an_error() {
    // As `gh api graphql` answers it: exit 1, the errors on both streams.
    let fake = Fake::new(
        &fixture("missing"),
        "gh: Could not resolve to an issue or pull request with the number of 4711.\n",
        1,
    );
    let error = format!("{:#}", fake.read().await.unwrap_err());
    assert!(error.contains("Could not resolve"), "no reason in: {error}");

    // An answer without the issue is no issue either, whatever `gh` exits with.
    let none = r#"{"data": {"repository": {"issueOrPullRequest": null}}}"#;
    assert!(Fake::new(none, "", 0).read().await.is_err());
}

#[tokio::test]
async fn a_failed_call_is_an_error() {
    // Also when what `gh` printed looks like an issue.
    let fake = Fake::new(&fixture("untouched"), "gh: Bad Gateway (HTTP 502)\n", 1);
    let error = format!("{:#}", fake.read().await.unwrap_err());
    assert!(error.contains("Bad Gateway"), "no reason in: {error}");

    // An answer that cannot be understood.
    assert!(Fake::new("", "", 0).read().await.is_err());
    assert!(Fake::new("<html>oops", "", 0).read().await.is_err());

    // A `gh` that cannot be started.
    let gh = Gh::with_bin("/nonexistent/gh");
    assert!(read(&gh, REPO, NUMBER).await.is_err());
}

#[tokio::test]
async fn one_call_reads_that_issue_and_writes_nothing() {
    let fake = Fake::stored("body_edits");
    fake.read().await.unwrap();

    assert_eq!(fake.noted("gh.calls"), "call\n", "not one answer of GitHub");
    let args = fake.noted("gh.args");
    for wanted in ["api", "graphql", "acme-corp", "widget-box", "4711"] {
        assert!(args.contains(wanted), "no {wanted} in: {args}");
    }
    assert!(!args.contains("mutation"), "it writes: {args}");
}
