mod common;
use b42_runner::workspace;
use common::{git, remote};

#[test]
fn sys2_clone_is_depth_1_without_tags_single_branch() {
    let (_t, url, sha) = remote();
    let d = tempfile::tempdir().unwrap();
    let dest = d.path().join("work");
    let base = workspace::prepare(&url, "main", &dest).unwrap();
    assert_eq!(base, sha);
    assert_eq!(
        git(&dest, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert_eq!(git(&dest, &["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(git(&dest, &["tag"]), "");
    let refs = git(
        &dest,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/remotes",
            "refs/tags",
        ],
    );
    // git before 2.48 also writes the symref `origin/HEAD` here.
    let branches: Vec<_> = refs
        .lines()
        .filter(|r| *r != "refs/remotes/origin/HEAD")
        .collect();
    assert_eq!(branches, ["refs/remotes/origin/main"], "{refs}");
}

#[test]
fn sys2_clone_of_unknown_branch_fails() {
    let (_t, url, _) = remote();
    let d = tempfile::tempdir().unwrap();
    assert!(workspace::prepare(&url, "nope", &d.path().join("w")).is_err());
}

#[test]
fn rebase_fetch_merge_head_makes_the_branch_and_its_history_available() {
    let (_t, url, sha) = remote();
    let d = tempfile::tempdir().unwrap();
    let dest = d.path().join("work");
    workspace::prepare(&url, "other", &dest).unwrap();
    assert!(workspace::fetch_merge_head(&url, &dest, "nope").is_err());
    let head = workspace::fetch_merge_head(&url, &dest, "main").unwrap();
    assert_eq!(head, sha);
    assert_eq!(git(&dest, &["rev-parse", "origin/main"]), sha);
    assert_eq!(
        git(&dest, &["rev-parse", "--is-shallow-repository"]),
        "false"
    );
    assert_eq!(git(&dest, &["rev-list", "--count", "origin/main"]), "3");
    // A second call (the clone is whole already) works too.
    assert_eq!(
        workspace::fetch_merge_head(&url, &dest, "main").unwrap(),
        sha
    );
}
