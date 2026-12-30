//! SYS-143: the guarded one file commit on GitHub (arc42 06 "A step asks, the owner
//! answers": commit only if the file is still as read).

mod common;

use b42_bug::ports::{CodeHost, RepoRef};
use b42_wire::gh::Gh;
use b42_wire::github::GitHub;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use common::FakeGh;
use std::path::Path;

const PATH: &str = "docs/bugs/12/handoffs/reproduce.md";
const READ: &str = "## Owner answers\nnone\n";
const TEXT: &str = "## Owner answers\nKeep `them` — 100% & \"all\".\n";

fn repo() -> RepoRef {
    RepoRef {
        id: 1,
        name: "demo".into(),
        github: "o/r".into(),
        default_branch: "main".into(),
    }
}

fn get() -> String {
    format!("GET repos/o/r/contents/{PATH}?ref=bug/12")
}

fn put() -> String {
    format!("PUT repos/o/r/contents/{PATH}")
}

/// The contents answer for a file holding `text`, blob `abc123`.
fn contents(text: &str) -> String {
    serde_json::json!({"content": STANDARD.encode(text), "sha": "abc123"}).to_string()
}

async fn commit(bin: &Path) -> anyhow::Result<()> {
    let hub = GitHub::new(
        Gh::with_bin(bin.display().to_string()),
        "https://github.com",
    );
    hub.commit_file(&repo(), "bug/12", PATH, READ, TEXT, "Answer item 7")
        .await
}

fn writes(gh: &FakeGh) -> Vec<String> {
    gh.calls()
        .into_iter()
        .filter(|c| !c.starts_with("api -X GET "))
        .collect()
}

#[tokio::test]
async fn a_file_still_as_read_is_committed_to_the_branch() {
    let (bin, gh) = FakeGh::new("commit-file")
        .route(&get(), &contents(READ))
        .route(&put(), "{\"commit\": {\"sha\": \"def456\"}}")
        .build();

    commit(&bin).await.unwrap();

    let writes = writes(&gh);
    assert_eq!(writes.len(), 1, "one commit: {writes:?}");
    let call = &writes[0];
    assert!(call.starts_with(&format!("api -X {} ", put())), "{call}");
    for field in [
        format!("content={}", STANDARD.encode(TEXT)),
        "sha=abc123".into(),
        "branch=bug/12".into(),
        "message=Answer item 7".into(),
    ] {
        assert!(call.contains(&field), "{field}: {call}");
    }
}

#[tokio::test]
async fn a_file_changed_since_it_was_read_is_not_committed() {
    let (bin, gh) = FakeGh::new("commit-changed")
        .route(&get(), &contents("## Owner answers\nAnother's text.\n"))
        .route(&put(), "{}")
        .build();

    assert!(commit(&bin).await.is_err());
    assert!(writes(&gh).is_empty(), "{:?}", gh.calls());
}

#[tokio::test]
async fn a_file_that_is_gone_is_not_made_again() {
    let (bin, gh) = FakeGh::new("commit-gone")
        .fail(&get(), 404, "gh: Not Found")
        .route(&put(), "{}")
        .build();

    assert!(commit(&bin).await.is_err());
    assert!(writes(&gh).is_empty(), "{:?}", gh.calls());
}

#[tokio::test]
async fn a_commit_that_github_refuses_is_an_error() {
    let (bin, gh) = FakeGh::new("commit-refused")
        .route(&get(), &contents(READ))
        .fail(&put(), 409, "gh: is at 999 but expected abc123")
        .build();

    assert!(commit(&bin).await.is_err());
    assert_eq!(writes(&gh).len(), 1, "{:?}", gh.calls());
}
