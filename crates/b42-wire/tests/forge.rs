mod common;

use b42_bug::ports::*;
use b42_wire::gh::Gh;
use b42_wire::github::GitHub;
use common::*;
use std::path::PathBuf;

fn repo() -> RepoRef {
    RepoRef {
        id: 1,
        name: "demo".into(),
        github: "o/r".into(),
        default_branch: "main".into(),
    }
}

fn hub(f: FakeGh) -> (GitHub, FakeGh) {
    let (bin, f) = f.build();
    (
        GitHub::new(
            Gh::with_bin(bin.display().to_string()),
            "https://github.com",
        ),
        f,
    )
}

const ISSUES: &str = r#"[
 {"number": 7, "node_id": "I_7", "user": {"login": "o"}, "title": "Zero discount gives -0.00", "body": "prints -0.00", "labels": [{"name": "bug"}]},
 {"number": 8, "title": "A pull request", "body": "x", "pull_request": {"url": "u"}},
 {"number": 9, "node_id": "I_9", "user": {"login": "o"}, "title": "No body", "body": null}
]"#;

const CHECKS_PENDING: &str = r#"{"total_count": 2, "check_runs": [
 {"name": "rust", "status": "completed", "conclusion": "success", "html_url": "https://github.com/o/r/runs/1"},
 {"name": "markdown", "status": "in_progress", "conclusion": null, "html_url": "https://github.com/o/r/runs/2"}]}"#;

const CHECKS_OK: &str = r#"{"total_count": 1, "check_runs": [
 {"name": "rust", "status": "completed", "conclusion": "success", "html_url": "https://github.com/o/r/runs/1"}]}"#;

const CHECKS_RED: &str = r#"{"total_count": 1, "check_runs": [
 {"name": "rust", "status": "completed", "conclusion": "failure", "html_url": "https://github.com/o/r/runs/1"}]}"#;

const RUNS: &str = r#"{"total_count": 2, "workflow_runs": [
 {"id": 444, "conclusion": "success", "html_url": "https://github.com/o/r/actions/runs/444"},
 {"id": 555, "conclusion": "failure", "html_url": "https://github.com/o/r/actions/runs/555"}]}"#;

fn junit() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/junit.xml")
}

/// The answer to the edits query: nobody edited or renamed.
const NO_EDITS: &str = r#"{"data": {"node": {
 "userContentEdits": {"pageInfo": {"hasNextPage": false}, "nodes": []},
 "timelineItems": {"nodes": []},
 "renames": {"pageInfo": {"hasPreviousPage": false}, "nodes": []}}}}"#;

#[tokio::test]
async fn sys1_open_bugs_lists_issues_not_pull_requests() {
    let (bin, f) = FakeGh::new("issues")
        .route(
            "GET repos/o/r/issues?labels=bug&state=open&per_page=100",
            ISSUES,
        )
        .build_by_number(&[
            (
                7,
                issue_answer("Zero discount gives -0.00", "prints -0.00", Some("o"), &[]),
            ),
            (9, issue_answer("No body", "", Some("o"), &[])),
        ]);
    let h = GitHub::new(
        Gh::with_bin(bin.display().to_string()),
        "https://github.com",
    );
    let listed = vec![
        Issue {
            number: 7,
            title: "Zero discount gives -0.00".into(),
            body: "prints -0.00".into(),
        },
        Issue {
            number: 9,
            title: "No body".into(),
            body: String::new(),
        },
    ];
    const LIST: &str = "api -X GET repos/o/r/issues?labels=bug&state=open&per_page=100";
    assert_eq!(h.intake_bugs(&repo()).await.unwrap(), listed);
    let calls = f.calls();
    let (reads, others): (Vec<_>, Vec<_>) = calls
        .iter()
        .partition(|c| c.starts_with("api -X POST graphql "));
    assert_eq!(others, [LIST]);
    // One edits query for each of the two issues, none for the pull request.
    let asked: Vec<_> = reads.iter().map(|c| c.rsplit(' ').next()).collect();
    assert_eq!(asked, [Some("number=7"), Some("number=9")]);
    // `open_bugs` only lists.
    assert_eq!(h.open_bugs(&repo()).await.unwrap(), listed);
    assert_eq!(f.calls()[calls.len()..], [LIST]);
}

#[tokio::test]
async fn sys7_close_comments_then_closes_the_issue() {
    let (h, f) = hub(FakeGh::new("close")
        .route("POST repos/o/r/issues/7/comments", "{}")
        .route("PATCH repos/o/r/issues/7", "{}"));
    h.close(&repo(), 7, "Fixed in abc").await.unwrap();
    assert_eq!(
        f.calls(),
        [
            "api -X POST repos/o/r/issues/7/comments -f body=Fixed in abc",
            "api -X PATCH repos/o/r/issues/7 -f state=closed -f state_reason=completed",
        ]
    );
}

#[tokio::test]
async fn sys5_comment_posts_to_the_issue() {
    let (h, f) = hub(FakeGh::new("comment").route("POST repos/o/r/issues/7/comments", "{}"));
    h.comment(&repo(), 7, "Fix proposed in #101.")
        .await
        .unwrap();
    assert_eq!(
        f.calls(),
        ["api -X POST repos/o/r/issues/7/comments -f body=Fix proposed in #101."]
    );
}

#[tokio::test]
async fn read_file_decodes_base64_and_maps_404_to_none() {
    // GitHub wraps base64 at 60 columns with newlines.
    let body =
        r#"{"type":"file","encoding":"base64","content":"dGVzdCA9ICJ1diBydW4g\ncHl0ZXN0Igo=\n"}"#;
    let (h, f) = hub(FakeGh::new("read")
        .route("GET repos/o/r/contents/bureau42.toml?ref=main", body)
        .route("GET repos/o/r/contents/tests/a%20b.py?ref=bug/7", body));
    let got = h.read_file(&repo(), "main", "bureau42.toml").await.unwrap();
    assert_eq!(got.as_deref(), Some("test = \"uv run pytest\"\n"));
    assert!(
        h.read_file(&repo(), "main", "nope.toml")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        h.read_file(&repo(), "bug/7", "tests/a b.py")
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(f.calls().len(), 3);
}

#[tokio::test]
async fn read_file_reports_other_errors() {
    let (h, _) =
        hub(FakeGh::new("read500").fail("GET repos/o/r/contents/x?ref=main", 500, "Server Error"));
    assert!(h.read_file(&repo(), "main", "x").await.is_err());
}

#[tokio::test]
async fn sys5_open_pr_posts_head_base_title_and_body() {
    let (h, f) = hub(FakeGh::new("pr").route("POST repos/o/r/pulls", r#"{"number": 101}"#));
    let n = h
        .open_pr(&repo(), "bug/7", "Fix #7: t", "body")
        .await
        .unwrap();
    assert_eq!(n, 101);
    assert_eq!(
        f.calls(),
        ["api -X POST repos/o/r/pulls -f title=Fix #7: t -f head=bug/7 -f base=main -f body=body"]
    );
}

#[tokio::test]
async fn open_pr_finds_the_pull_request_that_exists_already() {
    let (h, f) = hub(FakeGh::new("pr-exists")
        .fail(
            "POST repos/o/r/pulls",
            422,
            "Validation Failed: A pull request already exists for o:bug/7.",
        )
        .route(
            "GET repos/o/r/pulls?head=o:bug/7&state=open",
            r#"[{"number": 99}]"#,
        ));
    assert_eq!(h.open_pr(&repo(), "bug/7", "t", "b").await.unwrap(), 99);
    assert_eq!(f.calls().len(), 2);
}

#[tokio::test]
async fn pr_merge_sha_is_set_only_when_merged() {
    let merged = r#"{"state":"closed","merged":true,"merge_commit_sha":"m1","head":{"sha":"h"},"base":{"ref":"main"},"mergeable":null}"#;
    let open = r#"{"state":"open","merged":false,"head":{"sha":"h"},"base":{"ref":"main"},"mergeable":true}"#;
    let (h, _) = hub(FakeGh::new("merge")
        .route("GET repos/o/r/pulls/5", merged)
        .route("GET repos/o/r/pulls/6", open));
    assert_eq!(
        h.pr_merge_sha(&repo(), 5).await.unwrap().as_deref(),
        Some("m1")
    );
    assert_eq!(h.pr_merge_sha(&repo(), 6).await.unwrap(), None);
}

#[tokio::test]
async fn ci_is_pending_while_a_check_runs_and_success_carries_the_url() {
    let (h, f) = hub(FakeGh::new("ci-ok")
        .route(
            "GET repos/o/r/commits/aaa/check-runs?per_page=100",
            CHECKS_PENDING,
        )
        .route(
            "GET repos/o/r/commits/bbb/check-runs?per_page=100",
            CHECKS_OK,
        ));
    assert_eq!(
        h.ci_status(&repo(), "aaa").await.unwrap(),
        CiStatus::Pending
    );
    assert_eq!(
        h.main_ci_status(&repo(), "bbb").await.unwrap(),
        CiStatus::Success {
            url: "https://github.com/o/r/runs/1".into()
        }
    );
    assert_eq!(f.calls().len(), 2, "no artifact calls without a failure");
}

#[tokio::test]
async fn sys3_ci_failure_brings_the_junit_tests_the_log_tail_and_the_run_url() {
    let log: String = (1..=300).map(|i| format!("log line {i}\n")).collect();
    let (h, f) = hub(FakeGh::new("ci-red")
        .route(
            "GET repos/o/r/commits/ccc/check-runs?per_page=100",
            CHECKS_RED,
        )
        .route("GET repos/o/r/actions/runs?head_sha=ccc&per_page=20", RUNS)
        .artifact("run download 555", &junit())
        .route("run view 555", &log));
    let st = h.ci_status(&repo(), "ccc").await.unwrap();
    let CiStatus::Failure { url, failed, log } = st else {
        panic!("expected a failure");
    };
    assert_eq!(url, "https://github.com/o/r/actions/runs/555");
    let ids: Vec<String> = failed
        .iter()
        .map(|t| format!("{}::{}", t.classname, t.name))
        .collect();
    assert_eq!(
        ids,
        [
            "tests.test_model::test_discount_equal_to_subtotal_gives_zero",
            "tests.test_model::test_vat_rate[0.07]",
            "tests.test_model::test_vat_rate[0.19]",
            "tests.test_render::test_import_error",
        ]
    );
    assert_eq!(log.lines().count(), 200);
    assert!(log.starts_with("log line 101") && log.ends_with("log line 300"));

    let calls = f.calls();
    assert_eq!(calls.len(), 4);
    assert!(
        calls[2].starts_with("run download 555 -R o/r -n junit -D "),
        "{}",
        calls[2]
    );
    assert_eq!(calls[3], "run view 555 -R o/r --log-failed");
}

#[tokio::test]
async fn ci_failure_without_a_junit_artifact_still_reports_the_log() {
    let (h, _) = hub(FakeGh::new("ci-nojunit")
        .route(
            "GET repos/o/r/commits/ddd/check-runs?per_page=100",
            CHECKS_RED,
        )
        .route("GET repos/o/r/actions/runs?head_sha=ddd&per_page=20", RUNS)
        .route("run view 555", "boom\n"));
    let CiStatus::Failure { failed, log, .. } = h.ci_status(&repo(), "ddd").await.unwrap() else {
        panic!("expected a failure");
    };
    assert!(failed.is_empty());
    assert_eq!(log, "boom");
}

#[tokio::test]
async fn ci_failure_without_a_workflow_run_names_the_failing_checks() {
    let (h, _) = hub(FakeGh::new("ci-norun")
        .route(
            "GET repos/o/r/commits/eee/check-runs?per_page=100",
            CHECKS_RED,
        )
        .route(
            "GET repos/o/r/actions/runs?head_sha=eee&per_page=20",
            r#"{"workflow_runs": []}"#,
        ));
    let CiStatus::Failure { url, log, .. } = h.ci_status(&repo(), "eee").await.unwrap() else {
        panic!("expected a failure");
    };
    assert_eq!(url, "https://github.com/o/r/commit/eee/checks");
    assert_eq!(log, "Failing checks: rust");
}

#[tokio::test]
async fn sys16_open_features_asks_for_the_feature_label_and_skips_pull_requests() {
    let (bin, _f) = FakeGh::new("features")
        .route(
            "GET repos/o/r/issues?labels=feature&state=open&per_page=100",
            ISSUES,
        )
        .route("POST graphql", NO_EDITS)
        .build_by_number(&[
            (7, issue_answer("Checked 7", "read 7", Some("o"), &[])),
            (9, issue_answer("Checked 9", "read 9", Some("o"), &[])),
        ]);
    let h = GitHub::new(
        Gh::with_bin(bin.display().to_string()),
        "https://github.com",
    );
    let got = b42_feature::FeatureForge::open_features(&h, &repo())
        .await
        .unwrap();
    // The text handed on is the one that was checked, not the list's.
    let got: Vec<_> = got
        .iter()
        .map(|i| (i.number, i.title.as_str(), i.body.as_str()))
        .collect();
    assert_eq!(
        got,
        [(7, "Checked 7", "read 7"), (9, "Checked 9", "read 9")]
    );
}

#[tokio::test]
async fn sys32_edit_pr_body_patches_the_pull_request() {
    let (h, f) = hub(FakeGh::new("edit-body").route("PATCH repos/o/r/pulls/101", "{}"));
    h.edit_pr_body(&repo(), 101, "the brief").await.unwrap();
    assert_eq!(
        f.calls(),
        ["api -X PATCH repos/o/r/pulls/101 -f body=the brief"]
    );
}

#[tokio::test]
async fn sys32_branch_commits_lists_the_compare_commits_oldest_first_with_merges_marked() {
    let (h, f) = hub(FakeGh::new("branch-commits").route(
        "GET repos/o/r/compare/main...feature/3?per_page=100&page=1",
        r#"{"commits": [
 {"commit": {"message": "Shape #3: t\n\nbody"}, "parents": [{"sha": "a"}]},
 {"commit": {"message": "Merge origin/main"}, "parents": [{"sha": "b"}, {"sha": "c"}]}]}"#,
    ));
    let c = h.branch_commits(&repo(), "feature/3").await.unwrap();
    assert_eq!(
        c,
        vec![
            BranchCommit {
                message: "Shape #3: t\n\nbody".into(),
                merge: false
            },
            BranchCommit {
                message: "Merge origin/main".into(),
                merge: true
            },
        ]
    );
    assert_eq!(f.calls().len(), 1);
}

const RUNS_GREEN: &str = r#"{"workflow_runs": [
 {"id": 444, "conclusion": "success", "html_url": "https://github.com/o/r/actions/runs/444"}]}"#;

#[tokio::test]
async fn sys47_ci_tests_reads_the_cases_of_a_green_run() {
    let (h, _) = hub(FakeGh::new("ci-cases")
        .route(
            "GET repos/o/r/actions/runs?head_sha=ggg&per_page=20",
            RUNS_GREEN,
        )
        .artifact("run download 444", &junit()));
    let cases = h.ci_tests(&repo(), "ggg").await.unwrap().unwrap();
    assert_eq!(cases.len(), 6);
}

#[tokio::test]
async fn sys47_ci_tests_without_a_readable_report_says_why() {
    let cut = std::env::temp_dir().join(format!("b42-cut-{}.xml", std::process::id()));
    std::fs::write(
        &cut,
        "<testsuites><testsuite><testcase classname=\"a\" name=\"b\" />",
    )
    .unwrap();
    let (h, _) = hub(FakeGh::new("ci-cut")
        .route(
            "GET repos/o/r/actions/runs?head_sha=hhh&per_page=20",
            RUNS_GREEN,
        )
        .artifact("run download 444", &cut));
    let why = h.ci_tests(&repo(), "hhh").await.unwrap().unwrap_err();
    assert!(why.contains("unreadable"), "{why}");
    std::fs::remove_file(&cut).unwrap();

    let (h, _) = hub(FakeGh::new("ci-green-nojunit").route(
        "GET repos/o/r/actions/runs?head_sha=iii&per_page=20",
        RUNS_GREEN,
    ));
    let why = h.ci_tests(&repo(), "iii").await.unwrap().unwrap_err();
    assert!(why.contains("`junit` artifact"), "{why}");
}

#[tokio::test]
async fn sys49_create_bug_posts_an_issue_labelled_bug() {
    let (h, f) = hub(FakeGh::new("newbug").route("POST repos/o/r/issues", r#"{"number": 12}"#));
    let n = h.create_bug(&repo(), "Red", "why").await.unwrap();
    assert_eq!(n, 12);
    assert_eq!(
        f.calls(),
        ["api -X POST repos/o/r/issues -f title=Red -f body=why -f labels[]=bug"]
    );
}

#[tokio::test]
async fn sys3_test_report_waits_for_ci_and_reads_red_runs_too() {
    let (h, _) = hub(FakeGh::new("report-pending").route(
        "GET repos/o/r/commits/aaa/check-runs?per_page=100",
        CHECKS_PENDING,
    ));
    assert_eq!(
        h.test_report(&repo(), "aaa").await.unwrap(),
        Report::Pending
    );

    let (h, _) = hub(FakeGh::new("report-red")
        .route(
            "GET repos/o/r/commits/bbb/check-runs?per_page=100",
            CHECKS_RED,
        )
        .route("GET repos/o/r/actions/runs?head_sha=bbb&per_page=20", RUNS)
        .artifact("run download 444", &junit())
        .artifact("run download 555", &junit()));
    let Report::Cases(cases) = h.test_report(&repo(), "bbb").await.unwrap() else {
        panic!("no cases");
    };
    assert_eq!(cases.len(), 12);

    let (h, _) = hub(FakeGh::new("report-missing")
        .route(
            "GET repos/o/r/commits/ccc/check-runs?per_page=100",
            CHECKS_OK,
        )
        .route("GET repos/o/r/actions/runs?head_sha=ccc&per_page=20", RUNS));
    let got = h.test_report(&repo(), "ccc").await.unwrap();
    assert!(
        matches!(&got, Report::Missing(why) if why.contains("`junit` artifact")),
        "{got:?}"
    );
}

#[tokio::test]
async fn sys35_parent_sha_is_the_first_parent() {
    let (h, _) = hub(FakeGh::new("parent").route(
        "GET repos/o/r/commits/ddd",
        r#"{"sha":"ddd","parents":[{"sha":"ppp"},{"sha":"qqq"}]}"#,
    ));
    assert_eq!(h.parent_sha(&repo(), "ddd").await.unwrap(), "ppp");
}
