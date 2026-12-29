//! SYS-16: `b42 feature` against a fake `gh` binary and a private schema.

use b42_testdb::TestSchema;
use sqlx::postgres::PgPoolOptions;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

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
    c.env("PATH", path)
        .env_remove("B42_DATABASE_URL")
        // Never the owner's Keychain item: it opens the live database.
        .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent");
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
        "feature: F42 https://github.com/o/r/issues/42"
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
    let schema = TestSchema::create("feat_cli").await;
    let url = schema.url.clone();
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
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "1\tdemo F3\tidea\tExport as CSV\tlater"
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
    for n in ["0", "6"] {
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
    let schema = TestSchema::create("feat_pane").await;
    let url = schema.url.clone();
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
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("no feature with issue number 99"),
        "{out:?}"
    );
    assert!(!gh.path().join("calls").exists(), "99 is no idea text");
}

/// A schema with the repository `o/r` and the milestone M1.
async fn with_m1(tag: &str) -> (TestSchema, sqlx::PgPool) {
    let schema = TestSchema::create(tag).await;
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&schema.url)
        .await
        .unwrap();
    b42_store::migrate(&pool).await.unwrap();
    sqlx::query("insert into repos (name, github) values ('demo', 'o/r')")
        .execute(&pool)
        .await
        .unwrap();
    let m = b42_feature::milestone::create(&pool, "Export", "Invoices can be exported")
        .await
        .unwrap();
    assert_eq!(m, 1);
    (schema, pool)
}

/// `(issue number, title, body, state, milestone)` of every recorded feature.
async fn recorded(pool: &sqlx::PgPool) -> Vec<(i32, String, String, String, Option<i64>)> {
    sqlx::query_as(
        "select issue_number, title, body, state, milestone_id from features order by id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// What intake would find new, with the issue `number` open on GitHub.
async fn intake_of(pool: &sqlx::PgPool, number: i32, title: &str) -> usize {
    let forge = b42_feature::fakes::FakeForge::default();
    forge.add(number, title, &["feature"], true);
    let repo: i64 = sqlx::query_scalar("select id from repos")
        .fetch_one(pool)
        .await
        .unwrap();
    b42_feature::intake::intake(pool, &forge, repo)
        .await
        .unwrap()
}

#[tokio::test]
async fn f149_a_new_idea_in_a_milestone_stands_at_once_in_m1_under_later() {
    let (schema, pool) = with_m1("feat_ms").await;
    let gh = fake_gh();
    let out = b42(&gh)
        .args(["feature", "export to PDF", "--milestone", "M1"])
        .env("B42_DATABASE_URL", &schema.url)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .contains("feature: F42 https://github.com/o/r/issues/42"),
        "{out:?}"
    );
    let calls = std::fs::read_to_string(gh.path().join("calls")).unwrap();
    assert!(
        calls.contains("issue create --repo o/r --title export to PDF --body  --label feature"),
        "{calls}"
    );
    assert_eq!(
        recorded(&pool).await,
        [(
            42,
            "export to PDF".to_owned(),
            String::new(),
            "idea".to_owned(),
            Some(1)
        )]
    );

    let list = b42(&gh)
        .args(["feature", "list"])
        .env("B42_DATABASE_URL", &schema.url)
        .output()
        .unwrap();
    assert!(list.status.success(), "{list:?}");
    assert_eq!(
        String::from_utf8_lossy(&list.stdout).trim(),
        "1\tdemo F42\tidea\texport to PDF\tlater"
    );

    assert_eq!(intake_of(&pool, 42, "export to PDF").await, 0, "known");
    assert_eq!(recorded(&pool).await.len(), 1);
}

#[tokio::test]
async fn f149_a_new_idea_in_a_milestone_is_recorded_with_title_and_body_as_intake_would() {
    let (schema, pool) = with_m1("feat_ms_body").await;
    let gh = fake_gh();
    let out = b42(&gh)
        .args(["feature", "--repo", "o/r", "--milestone", "1"])
        .arg("Export\n\nas PDF, with a header")
        .env("B42_DATABASE_URL", &schema.url)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        recorded(&pool).await,
        [(
            42,
            "Export".to_owned(),
            "Export\n\nas PDF, with a header".to_owned(),
            "idea".to_owned(),
            Some(1)
        )]
    );
}

#[tokio::test]
async fn f149_a_new_idea_in_an_unknown_milestone_opens_no_issue() {
    let (schema, pool) = with_m1("feat_ms_unknown").await;
    let gh = fake_gh();
    let out = b42(&gh)
        .args(["feature", "export to PDF", "--milestone", "M7"])
        .env("B42_DATABASE_URL", &schema.url)
        .output()
        .unwrap();
    assert!(!out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("no milestone M7"),
        "{out:?}"
    );
    let calls = std::fs::read_to_string(gh.path().join("calls")).unwrap_or_default();
    assert!(!calls.contains("issue create"), "{calls}");
    assert!(recorded(&pool).await.is_empty());
}

#[tokio::test]
async fn f149_a_failed_write_after_the_issue_names_intake_and_milestone_add() {
    // First the record of the feature fails, then only its milestone.
    for (tag, when) in [
        ("feat_ms_norecord", "true"),
        ("feat_ms_nomilestone", "new.milestone_id is not null"),
    ] {
        let (schema, pool) = with_m1(tag).await;
        sqlx::query(
            "create function refuse_write() returns trigger language plpgsql as \
             $$ begin raise exception 'write refused by the test'; end $$",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(&format!(
            "create trigger refuse_write before insert or update on features \
             for each row when ({when}) execute function refuse_write()"
        ))
        .execute(&pool)
        .await
        .unwrap();
        let gh = fake_gh();
        let out = b42(&gh)
            .args(["feature", "export to PDF", "--milestone", "M1"])
            .env("B42_DATABASE_URL", &schema.url)
            .output()
            .unwrap();
        assert!(!out.status.success(), "{tag}: {out:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("intake records the feature without a milestone"),
            "{tag}: {err}"
        );
        assert!(err.contains("b42 milestone add"), "{tag}: {err}");
        let calls = std::fs::read_to_string(gh.path().join("calls")).unwrap();
        assert!(calls.contains("issue create"), "{tag}: {calls}");
        assert!(recorded(&pool).await.iter().all(|f| f.4.is_none()), "{tag}");
    }
}

#[tokio::test]
async fn f149_the_one_function_for_the_pane_files_an_idea_in_a_milestone() {
    let (_schema, pool) = with_m1("feat_fn_ms").await;
    let forge = b42::forge::FakeForge::default();
    let issue = b42::feature::new_idea(&forge, "o/r", "export to PDF", Some((&pool, 1)))
        .await
        .unwrap();
    assert_eq!(forge.issues().len(), 1);
    assert_eq!(
        recorded(&pool).await,
        [(
            i32::try_from(issue.number).unwrap(),
            "export to PDF".to_owned(),
            String::new(),
            "idea".to_owned(),
            Some(1)
        )]
    );

    let unknown = b42::feature::new_idea(&forge, "o/r", "export to CSV", Some((&pool, 7))).await;
    assert!(unknown.is_err(), "{unknown:?}");
    assert_eq!(forge.issues().len(), 1, "no issue for an unknown milestone");
}

#[tokio::test]
async fn f149_the_one_function_for_the_pane_files_an_idea_without_a_milestone() {
    let forge = b42::forge::FakeForge::default();
    let issue = b42::feature::new_idea(&forge, "o/r", "export to CSV", None)
        .await
        .unwrap();
    let issues = forge.issues();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].number, issue.number);
    assert_eq!(issues[0].title, "export to CSV");
    assert_eq!(issues[0].labels, ["feature"]);
}
