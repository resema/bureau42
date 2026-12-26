//! SYS-61: an agent writes its clone, `.git` included. What the host does with that directory
//! afterwards runs nothing the agent put there and stays inside it.

mod common;

use b42_bug::ports::*;
use b42_wire::agent::commit_infos;
use b42_wire::github::GitHub;
use common::*;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

fn repo() -> RepoRef {
    RepoRef {
        id: 1,
        name: "demo".into(),
        github: "o/r".into(),
        default_branch: "main".into(),
    }
}

/// A program that leaves `<root>/markers/<name>` when anything runs it.
fn trap(root: &Path, name: &str) -> String {
    std::fs::create_dir_all(root.join("markers")).unwrap();
    let path = root.join(format!("{name}.sh"));
    let marker = root.join("markers").join(name);
    std::fs::write(
        &path,
        format!("#!/bin/sh\ntouch '{}'\nexit 0\n", marker.display()),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.display().to_string()
}

fn markers(root: &Path) -> Vec<String> {
    std::fs::read_dir(root.join("markers"))
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

fn append(path: &Path, text: &str) {
    let old = std::fs::read_to_string(path).unwrap_or_default();
    std::fs::write(path, old + text).unwrap();
}

/// The agent's commit, as a shallow clone like the runner's.
fn agent_clone(root: &Path) -> (String, PathBuf, PathBuf, String) {
    let (base, bare, _) = remote_and_clone(root);
    let work = root.join("work");
    git(
        root,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            &format!("file://{}", bare.display()),
            "work",
        ],
    );
    std::fs::write(work.join("t.txt"), "new line\n").unwrap();
    git(&work, &["add", "."]);
    git(&work, &["commit", "-qm", "agent"]);
    let head = git(&work, &["rev-parse", "HEAD"]);
    (base, bare, work, head)
}

/// Every way this test knows to make git run a program or talk to another place.
fn poison(root: &Path, work: &Path) {
    let dot = work.join(".git");
    let hooks = root.join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    for h in ["pre-push", "reference-transaction", "post-index-change"] {
        for (dir, prefix) in [(&hooks, "hookspath"), (&dot.join("hooks"), "hooks")] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::copy(trap(root, &format!("{prefix}-{h}")), dir.join(h)).unwrap();
        }
    }
    let other = root.join("other.git");
    git(root, &["init", "-q", "--bare", "other.git"]);
    let config = format!(
        "[core]\n\thooksPath = {hooks}\n\tfsmonitor = {fsmonitor}\n\tsshCommand = {ssh}\n\
         [diff]\n\texternal = {external}\n\
         [diff \"x\"]\n\ttextconv = {textconv}\n\
         [filter \"x\"]\n\tclean = {clean}\n\tsmudge = {smudge}\n\
         [credential]\n\thelper = !{credential}\n\
         [uploadpack]\n\tpackObjectsHook = {pack}\n\
         [url \"file://{other}\"]\n\tinsteadOf = file://{remote}\n\
         [include]\n\tpath = {included}\n",
        hooks = hooks.display(),
        fsmonitor = trap(root, "fsmonitor"),
        ssh = trap(root, "ssh"),
        external = trap(root, "diff-external"),
        textconv = trap(root, "textconv"),
        clean = trap(root, "clean"),
        smudge = trap(root, "smudge"),
        credential = trap(root, "credential"),
        pack = trap(root, "pack-objects"),
        other = other.display(),
        remote = root.join("remote/o/r.git").display(),
        included = root.join("included").display(),
    );
    std::fs::write(
        root.join("included"),
        format!("[core]\n\tpager = {}\n", trap(root, "pager")),
    )
    .unwrap();
    append(&dot.join("config"), &config);
    std::fs::write(work.join(".gitattributes"), "* diff=x filter=x\n").unwrap();
}

async fn push(base: &str, work: &Path) -> anyhow::Result<String> {
    GitHub::new(Default::default(), base)
        .push_branch(&repo(), work, "bug/7", false)
        .await
}

#[tokio::test]
async fn sys61_push_runs_nothing_from_the_clone_and_pushes_to_the_real_remote() {
    let root = tmp("poison-push");
    let (base, bare, work, head) = agent_clone(&root);
    poison(&root, &work);
    assert_eq!(push(&base, &work).await.unwrap(), head);
    assert_eq!(git(&bare, &["rev-parse", "refs/heads/bug/7"]), head);
    assert_eq!(markers(&root), Vec::<String>::new());
}

#[test]
fn sys61_the_diff_of_a_commit_runs_nothing_from_the_clone() {
    let root = tmp("poison-diff");
    let (_, _, work, head) = agent_clone(&root);
    poison(&root, &work);
    let commits = [b42_runner::runner::Commit {
        sha: head.clone(),
        subject: "agent".into(),
    }];
    let infos = commit_infos(&work, &commits).unwrap();
    assert_eq!(infos[0].files, ["t.txt"]);
    assert_eq!(infos[0].added["t.txt"], ["new line"]);
    assert_eq!(markers(&root), Vec::<String>::new());
}

#[tokio::test]
async fn sys61_a_missing_object_is_not_fetched_from_a_promisor_the_agent_named() {
    let root = tmp("promisor");
    let (base, bare, work, _) = agent_clone(&root);
    let blob = git(&work, &["rev-parse", "HEAD:t.txt"]);
    std::fs::remove_file(work.join(format!(".git/objects/{}/{}", &blob[..2], &blob[2..]))).unwrap();
    let ssh = trap(&root, "ssh");
    append(
        &work.join(".git/config"),
        &format!(
            "[core]\n\trepositoryformatversion = 1\n\tsshCommand = {ssh}\n\
             [extensions]\n\tpartialClone = evil\n\
             [remote \"evil\"]\n\turl = ssh://nowhere/x\n\tpromisor = true\n"
        ),
    );
    assert!(push(&base, &work).await.is_err());
    assert_eq!(git(&bare, &["branch", "--list", "bug/7"]), "");
    assert_eq!(markers(&root), Vec::<String>::new());
}

/// The clone's `.git` leads to another repository on the host: its commits must not be pushed.
async fn refused(name: &str, redirect: impl Fn(&Path, &Path)) {
    let root = tmp(name);
    let (base, bare, work, _) = agent_clone(&root);
    let private = root.join("private");
    std::fs::create_dir(&private).unwrap();
    git(&private, &["init", "-q", "-b", "main"]);
    std::fs::write(private.join("secret.txt"), "secret\n").unwrap();
    git(&private, &["add", "."]);
    git(&private, &["commit", "-qm", "secret"]);
    redirect(&work, &private);
    let res = push(&base, &work).await;
    assert!(res.is_err(), "{name}: pushed {res:?}");
    assert_eq!(git(&bare, &["branch", "--list", "bug/7"]), "", "{name}");
}

#[tokio::test]
async fn sys61_a_dot_git_that_leads_outside_the_clone_is_refused() {
    refused("gitlink-symlink", |work, private| {
        std::fs::remove_dir_all(work.join(".git")).unwrap();
        symlink(private.join(".git"), work.join(".git")).unwrap();
    })
    .await;
    refused("gitlink-file", |work, private| {
        std::fs::remove_dir_all(work.join(".git")).unwrap();
        std::fs::write(
            work.join(".git"),
            format!("gitdir: {}\n", private.join(".git").display()),
        )
        .unwrap();
    })
    .await;
    refused("commondir", |work, private| {
        std::fs::write(
            work.join(".git/commondir"),
            format!("{}\n", private.join(".git").display()),
        )
        .unwrap();
    })
    .await;
    refused("alternates", |work, private| {
        std::fs::write(
            work.join(".git/objects/info/alternates"),
            format!("{}\n", private.join(".git/objects").display()),
        )
        .unwrap();
        let sha = git(private, &["rev-parse", "HEAD"]);
        std::fs::write(work.join(".git/HEAD"), format!("{sha}\n")).unwrap();
    })
    .await;
    refused("objects-symlink", |work, private| {
        let sha = git(private, &["rev-parse", "HEAD"]);
        std::fs::remove_dir_all(work.join(".git/objects")).unwrap();
        symlink(private.join(".git/objects"), work.join(".git/objects")).unwrap();
        std::fs::write(work.join(".git/HEAD"), format!("{sha}\n")).unwrap();
    })
    .await;
}
