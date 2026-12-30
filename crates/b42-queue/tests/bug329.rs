//! Bug #329: a CI run cancelled by a newer push counts as red.

mod common;

use b42_gh::Gh;
use b42_queue::{GhCli, RunOpts, run_repo};
use common::TestDb;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

/// A fake `gh` for pull request 7. Its head is `aaa` until the queue reads the
/// checks of `aaa`: by then `bbb` is pushed, and `cancel-in-progress` has ended
/// the job on `aaa` after it ran steps. The checks of `bbb` are first running,
/// then green.
const SCRIPT: &str = r#"#!/bin/sh
dir=$(dirname "$0")
echo "$*" >> "$dir/calls.log"
pr() {
  printf '{"state": "open", "merged": false, "mergeable": true,
    "head": {"sha": "%s", "ref": "story/199/install",
             "repo": {"full_name": "o/r"}},
    "base": {"ref": "main", "repo": {"full_name": "o/r"}}}' "$1"
}
check() {
  printf '{"total_count": 1, "check_runs": [{"id": %s, "name": "ci / rust",
    "status": "%s", "conclusion": %s}]}' "$1" "$2" "$3"
}
case "$3 $4" in
  'GET repos/o/r/pulls/7')
    if [ -e "$dir/pushed" ]; then pr bbb; else pr aaa; fi ;;
  'GET repos/o/r/compare/main...aaa' | 'GET repos/o/r/compare/main...bbb')
    echo '{"behind_by": 0, "files": []}' ;;
  'GET repos/o/r/commits/aaa/check-runs')
    touch "$dir/pushed"
    check 1 completed '"cancelled"' ;;
  'GET repos/o/r/actions/jobs/1')
    echo '{"id": 1, "conclusion": "cancelled",
      "steps": [{"name": "Test", "conclusion": "cancelled"}]}' ;;
  'GET repos/o/r/commits/bbb/check-runs')
    if [ -e "$dir/running" ]; then
      check 2 completed '"success"'
    else
      touch "$dir/running"
      check 2 in_progress null
    fi ;;
  'PUT repos/o/r/pulls/7/merge') echo '{"sha": "m1"}' ;;
  *) echo 'gh: Not Found (HTTP 404)' >&2; exit 1 ;;
esac
"#;

#[tokio::test]
async fn bug329_a_check_cancelled_by_a_newer_push_is_not_a_failure() {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/r')")
        .await
        .unwrap();
    db.exec(
        "insert into queue_entries (repo_id, pr_number, branch, state)
         select id, 7, '', 'queued' from repos",
    )
    .await
    .unwrap();

    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("bug329-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let bin = dir.join("gh");
    std::fs::write(&bin, SCRIPT).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let forge = GhCli {
        gh: Gh::with_bin(bin.display().to_string()),
        ..GhCli::default()
    };
    let opts = RunOpts {
        poll: Duration::from_millis(5),
        timeout: Duration::from_secs(10),
    };

    run_repo(&db.pool, &forge, "demo", &opts).await.unwrap();

    let (state, merged, detail): (String, Option<String>, String) =
        sqlx::query_as("select state, merged_sha, detail from queue_entries")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let calls = std::fs::read_to_string(dir.join("calls.log")).unwrap();
    assert_eq!(
        (state.as_str(), merged.as_deref()),
        ("merged", Some("m1")),
        "entry: {detail}; calls:\n{calls}"
    );
    assert!(
        calls.contains("sha=bbb"),
        "merged on the new head:\n{calls}"
    );
    let items: i64 = sqlx::query_scalar("select count(*) from inbox_items")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(items, 0);
    db.drop().await;
}
