//! SYS-16: `b42 feature` against a fake `gh` binary and a private schema.

use sqlx::{Executor, postgres::PgPoolOptions};
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

fn base_url() -> String {
    std::env::var("B42_TEST_DATABASE_URL")
        .expect("B42_TEST_DATABASE_URL must point at a Postgres test database")
}

/// A directory holding a fake `gh`: it appends its arguments to `calls`,
/// answers `label list` with an empty list and `issue create` with a URL.
fn fake_gh() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("gh");
    std::fs::write(
        &p,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> {calls}\n\
             if [ \"$1 $2\" = 'label list' ]; then echo '[]'; fi\n\
             if [ \"$1 $2\" = 'issue list' ]; then echo '[]'; fi\n\
             if [ \"$1 $2\" = 'issue create' ]; then echo 'https://github.com/o/r/issues/42'; fi\n",
            calls = d.path().join("calls").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    d
}

fn b42(gh: &tempfile::TempDir) -> Command {
    let path = format!(
        "{}:{}",
        gh.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut c = Command::new(env!("CARGO_BIN_EXE_b42"));
    c.env("PATH", path).env_remove("B42_DATABASE_URL");
    c
}

#[test]
fn sys16_b42_feature_opens_an_issue_labelled_feature() {
    let gh = fake_gh();
    let out = b42(&gh)
        .args(["feature", "--repo", "o/r", "Export as CSV"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "feature: issue #42 https://github.com/o/r/issues/42"
    );
    let calls = std::fs::read_to_string(gh.path().join("calls")).unwrap();
    assert!(calls.contains("label create feature --repo o/r"), "{calls}");
    assert!(
        calls.contains("issue create --repo o/r --title Export as CSV --body  --label feature"),
        "{calls}"
    );
}

#[test]
fn sys16_b42_feature_with_empty_text_is_refused_without_calling_gh() {
    let gh = fake_gh();
    let out = b42(&gh)
        .args(["feature", "--repo", "o/r", "  "])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(!gh.path().join("calls").exists());
}

#[tokio::test]
async fn sys16_b42_feature_list_prints_the_recorded_features() {
    let schema = format!("t_feat_cli_{}", std::process::id());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&base_url())
        .await
        .unwrap();
    admin
        .execute(format!("create schema {schema}").as_str())
        .await
        .unwrap();
    let url = format!("{}?options=-csearch_path%3D{schema}", base_url());
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    sqlx::query("insert into repos (name, github) values ('demo', 'o/r')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into features (repo_id, issue_number, title) \
         select id, 3, 'Export as CSV' from repos",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let gh = fake_gh();
    let out = b42(&gh)
        .args(["feature", "list"])
        .env("B42_DATABASE_URL", &url)
        .output()
        .unwrap();
    admin
        .execute(format!("drop schema {schema} cascade").as_str())
        .await
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "1\tdemo#3\tidea\tExport as CSV"
    );
}

#[test]
fn sys27_seed_feature_files_the_idea_with_title_body_and_label() {
    let gh = fake_gh();
    let out = b42(&gh)
        .args(["demo", "seed-feature", "1", "--repo", "o/r"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "seed-feature 1: issue #42 https://github.com/o/r/issues/42"
    );
    let calls = std::fs::read_to_string(gh.path().join("calls")).unwrap();
    assert!(calls.contains("label create feature --repo o/r"), "{calls}");
    // The body has several lines, so check the pieces apart.
    assert!(
        calls.contains("issue create --repo o/r --title Add a gift wrapping fee to an invoice --body Some customers want"),
        "{calls}"
    );
    assert!(calls.contains("**Acceptance demo:**"), "{calls}");
    assert!(calls.trim_end().ends_with("--label feature"), "{calls}");
}

#[test]
fn sys27_seed_feature_with_an_unknown_number_is_refused_without_calling_gh() {
    for n in ["0", "5"] {
        let gh = fake_gh();
        let out = b42(&gh)
            .args(["demo", "seed-feature", n, "--repo", "o/r"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{n}: {out:?}");
        assert!(!gh.path().join("calls").exists(), "{n}");
    }
}

#[tokio::test]
async fn sys42_b42_feature_with_a_number_is_a_pane_not_an_idea_and_an_unknown_one_is_refused() {
    let schema = format!("t_feat_pane_{}", std::process::id());
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&base_url())
        .await
        .unwrap();
    admin
        .execute(format!("create schema {schema}").as_str())
        .await
        .unwrap();
    let url = format!("{}?options=-csearch_path%3D{schema}", base_url());
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    pool.close().await;
    let gh = fake_gh();
    let out = b42(&gh)
        .args(["feature", "99"])
        .env("B42_DATABASE_URL", &url)
        .output()
        .unwrap();
    admin
        .execute(format!("drop schema {schema} cascade").as_str())
        .await
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("no feature with issue number 99"),
        "{out:?}"
    );
    assert!(!gh.path().join("calls").exists(), "99 is no idea text");
}
