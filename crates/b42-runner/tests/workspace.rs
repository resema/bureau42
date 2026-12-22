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
    assert_eq!(refs, "refs/remotes/origin/main", "{refs}");
}

#[test]
fn sys2_clone_of_unknown_branch_fails() {
    let (_t, url, _) = remote();
    let d = tempfile::tempdir().unwrap();
    assert!(workspace::prepare(&url, "nope", &d.path().join("w")).is_err());
}
