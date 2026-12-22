mod common;

use b42_bug::ports::*;
use b42_wire::github::{GitHub, push_args};
use common::*;
use std::path::Path;

fn repo() -> RepoRef {
    RepoRef {
        id: 1,
        name: "demo".into(),
        github: "o/r".into(),
        default_branch: "main".into(),
    }
}

#[test]
fn the_push_command_asks_gh_for_credentials_and_changes_no_config() {
    assert_eq!(
        push_args("https://github.com/o/r.git", "bug/7", false),
        [
            "-c",
            "credential.helper=",
            "-c",
            "credential.helper=!gh auth git-credential",
            "push",
            "https://github.com/o/r.git",
            "HEAD:refs/heads/bug/7"
        ]
    );
    assert!(push_args("u", "b", true).contains(&"--force".to_string()));
}

fn commit(dir: &Path, file: &str, text: &str) {
    std::fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", file]);
}

#[tokio::test]
async fn push_branch_pushes_head_and_returns_its_sha() {
    let root = tmp("push");
    let (base, bare, clone) = remote_and_clone(&root);
    let hub = GitHub::new(Default::default(), &base);
    commit(&clone, "t.txt", "t\n");
    let head = git(&clone, &["rev-parse", "HEAD"]);
    let sha = hub
        .push_branch(&repo(), &clone, "bug/7", false)
        .await
        .unwrap();
    assert_eq!(sha, head);
    assert_eq!(git(&bare, &["rev-parse", "refs/heads/bug/7"]), head);
    // main is untouched
    assert_ne!(git(&bare, &["rev-parse", "refs/heads/main"]), head);
}

#[tokio::test]
async fn a_diverged_branch_needs_force() {
    let root = tmp("force");
    let (base, bare, clone) = remote_and_clone(&root);
    let hub = GitHub::new(Default::default(), &base);
    commit(&clone, "one.txt", "1\n");
    hub.push_branch(&repo(), &clone, "bug/7", false)
        .await
        .unwrap();
    // an earlier attempt is replaced: a different commit on the same base
    git(&clone, &["reset", "--hard", "HEAD~1"]);
    commit(&clone, "two.txt", "2\n");
    let head = git(&clone, &["rev-parse", "HEAD"]);
    assert!(
        hub.push_branch(&repo(), &clone, "bug/7", false)
            .await
            .is_err()
    );
    let sha = hub
        .push_branch(&repo(), &clone, "bug/7", true)
        .await
        .unwrap();
    assert_eq!(sha, head);
    assert_eq!(git(&bare, &["rev-parse", "refs/heads/bug/7"]), head);
}
