//! The queries behind `b42 board` and `b42 steps`, on a private schema.

mod common;

use b42_board::db::{load_board, load_cost, load_inbox, load_plan, load_prs, load_steps};
use b42_board::steps::StepLine;
use common::TestDb;

async fn seed(db: &TestDb) {
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
}

async fn bug(db: &TestDb, n: i32, state: &str) {
    db.exec(&format!(
        "insert into bugs (repo_id, issue_number, title, state) \
         select id, {n}, 'bug {n}', '{state}' from repos"
    ))
    .await
    .unwrap();
}

async fn run(db: &TestDb, owner: &str, issue: i32, step: &str, status: &str) {
    let (col, table) = if owner == "bug" {
        ("bug_id", "bugs")
    } else {
        ("feature_id", "features")
    };
    db.exec(&format!(
        "insert into step_runs ({col}, step, input_hash, status) \
         select id, '{step}', 'h-{step}-{status}', '{status}' from {table} where issue_number = {issue}"
    ))
    .await
    .unwrap();
}

fn line<'a>(lane: &'a [StepLine], label: &str) -> &'a StepLine {
    lane.iter().find(|s| s.label == label).unwrap()
}

fn refs(l: &StepLine) -> Vec<String> {
    l.items.iter().map(|i| i.reference.clone()).collect()
}

#[tokio::test]
async fn u4_needs_you_lists_open_items_with_the_holder_reference_and_skips_answered() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    db.exec(
        "insert into inbox_items (kind, subject, title, options) values \
         ('exception', 'bug #16', 'Bug #16: CI red', '{retry,drop}'), \
         ('intent', 'feature #21', 'gift wrapping', '{approve,\"send back\",drop}'), \
         ('question', 'loose', 'a question', '{yes,no}')",
    )
    .await
    .unwrap();
    db.exec(
        "insert into inbox_items (kind, subject, title, options, answer, answered_at) \
         values ('question', 'old', 'answered', '{yes}', 'yes', now())",
    )
    .await
    .unwrap();
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state, inbox_item_id) \
         select r.id, 16, 't', 'exception', i.id from repos r, inbox_items i \
         where i.subject = 'bug #16'",
    )
    .await
    .unwrap();
    db.exec(
        "insert into features (repo_id, issue_number, title, state, inbox_item_id) \
         select r.id, 21, 't', 'shaped', i.id from repos r, inbox_items i \
         where i.subject = 'feature #21'",
    )
    .await
    .unwrap();

    let v = load_board(&db.pool).await.unwrap();
    let got: Vec<_> = v
        .needs_you
        .iter()
        .map(|n| (n.reference.as_str(), n.kind.as_str()))
        .collect();
    // Inbox order: intent, cut, exception, question.
    assert_eq!(
        got,
        [
            ("demo F21", "intent"),
            ("demo#16", "exception"),
            ("loose", "question")
        ]
    );
    assert_eq!(v.needs_you[0].options, ["approve", "send back", "drop"]);
    db.drop().await;
}

#[tokio::test]
async fn u4_running_has_runs_then_ci_waits_then_queue_entries() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    bug(&db, 17, "fixing").await;
    bug(&db, 18, "fixing").await;
    db.exec("update bugs set red_sha = '5b6f9a5e1234' where issue_number = 18")
        .await
        .unwrap();
    db.exec(
        "insert into features (repo_id, issue_number, title) \
         select id, 23, 'VAT inside gross' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into step_runs (bug_id, step, input_hash, status, started_at, plan_usage) \
         select id, 'fix', 'h1', 'running', now() - interval '41 seconds', 0.02 \
         from bugs where issue_number = 17",
    )
    .await
    .unwrap();
    db.exec(
        "insert into step_runs (feature_id, step, input_hash, status, started_at) \
         select id, 'shape', 'h2', 'running', now() - interval '95 seconds' from features",
    )
    .await
    .unwrap();
    run(&db, "bug", 17, "reproduce", "succeeded").await;
    db.exec(
        "insert into queue_entries (repo_id, pr_number, branch, state) \
         select id, 19, 'bug/19', 'checking' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into queue_entries (repo_id, pr_number, branch, state) \
         select id, 20, 'bug/20', 'merged' from repos",
    )
    .await
    .unwrap();

    let v = load_board(&db.pool).await.unwrap();
    let got: Vec<_> = v
        .running
        .iter()
        .map(|r| (r.reference.as_str(), r.step.as_str(), r.run_id.is_some()))
        .collect();
    // The feature run started 95 s ago, the bug run 41 s ago: oldest first
    // would be wrong, newest first is the order.
    assert_eq!(
        got,
        [
            ("demo#17", "fix", true),
            ("demo F23", "shape", true),
            ("demo#18", "waiting for CI", false),
            ("queue", "PR #19", false),
        ],
        "{:?}",
        v.running
    );
    let fix = &v.running[0];
    assert!((40..50).contains(&fix.elapsed_secs), "{}", fix.elapsed_secs);
    assert_eq!(fix.cost_pu, Some(0.02));
    assert_eq!(v.running[1].note, "VAT inside gross");
    assert_eq!(v.running[2].note, "on 5b6f9a5");
    assert_eq!(v.running[3].note, "CI on main");
    db.drop().await;
}

#[tokio::test]
async fn u4_shipped_today_has_pr_sha_duration_and_total_cost() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state, pr_number, merge_sha, \
                           created_at, updated_at) \
         select id, 10, 'rounding of exact halves', 'done', 11, '5dc864b9999', \
                now() - interval '3 minutes 30 seconds', now() from repos",
    )
    .await
    .unwrap();
    // Shipped two days ago: not shown.
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state, created_at, updated_at) \
         select id, 9, 'old', 'done', now() - interval '2 days', now() - interval '2 days' \
         from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into step_runs (bug_id, step, input_hash, status, plan_usage) \
         select id, s, 'h' || s, 'succeeded', 0.11 \
         from bugs, unnest(array['reproduce','fix']) s where issue_number = 10",
    )
    .await
    .unwrap();

    let v = load_board(&db.pool).await.unwrap();
    assert_eq!(v.shipped_today.len(), 1);
    let s = &v.shipped_today[0];
    assert_eq!(
        (
            s.reference.as_str(),
            s.title.as_str(),
            s.pr,
            s.commit.as_str()
        ),
        ("demo#10", "rounding of exact halves", 11, "5dc864b")
    );
    assert!((s.minutes - 3.5).abs() < 0.11, "{}", s.minutes);
    assert!(
        (v.shipped_cost_pu - 0.22).abs() < 1e-9,
        "{}",
        v.shipped_cost_pu
    );
    db.drop().await;
}

#[tokio::test]
async fn bug137_shipped_today_has_todays_shipped_stories_and_their_cost() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    bug(&db, 10, "done").await;
    db.exec(
        "insert into features (repo_id, issue_number, title, state) \
         select id, 4, 'f', 'building' from repos",
    )
    .await
    .unwrap();
    // Stories `a` and `b` shipped today, `old` two days ago, `open` not yet.
    db.exec(
        "insert into stories (feature_id, story_id, position, title, after, paths, spec, \
                              state, shipped_at) \
         select f.id, v.sid, v.pos, 'story ' || v.sid, '{}', '{x.rs}', 's', v.st, v.at \
         from features f, (values \
           ('a', 0, 'shipped', now()), \
           ('b', 1, 'shipped', now()), \
           ('old', 2, 'shipped', now() - interval '2 days'), \
           ('open', 3, 'building', null)) v(sid, pos, st, at)",
    )
    .await
    .unwrap();
    db.exec(
        "insert into step_runs (bug_id, step, input_hash, status, plan_usage) \
         select id, 'fix', 'h', 'succeeded', 0.11 from bugs",
    )
    .await
    .unwrap();
    // The run without a story belongs to no shipped item.
    db.exec(
        "insert into step_runs (feature_id, story_id, step, input_hash, status, plan_usage) \
         select f.id, v.sid, v.step, v.hash, 'succeeded', v.pu \
         from features f, (values \
           ('a', 'test', 'a-test', 0.05), \
           ('a', 'build', 'a-build', 0.07), \
           ('b', 'build', 'b-build', 0.14), \
           ('old', 'build', 'old-build', 5.0), \
           ('open', 'build', 'open-build', 3.0), \
           (null, 'shape', 'shape', 2.0)) v(sid, step, hash, pu)",
    )
    .await
    .unwrap();

    let v = load_board(&db.pool).await.unwrap();
    let mut titles: Vec<_> = v.shipped_today.iter().map(|s| s.title.as_str()).collect();
    titles.sort_unstable();
    assert_eq!(titles, ["bug 10", "story a", "story b"]);
    assert!(
        (v.shipped_cost_pu - 0.37).abs() < 1e-9,
        "{}",
        v.shipped_cost_pu
    );
    db.drop().await;
}

#[tokio::test]
async fn u4_empty_database_gives_an_empty_panel() {
    let db = TestDb::migrated().await;
    let v = load_board(&db.pool).await.unwrap();
    assert!(v.needs_you.is_empty() && v.running.is_empty() && v.shipped_today.is_empty());
    assert_eq!(v.shipped_cost_pu, 0.0);
    assert!(!v.daemon.alive);
    db.drop().await;
}

#[tokio::test]
async fn u3_daemon_line_follows_the_heartbeat() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    bug(&db, 1, "recorded").await;
    // Database writes alone do not make the daemon alive.
    let v = load_board(&db.pool).await.unwrap();
    assert!(!v.daemon.alive);
    assert_eq!(v.daemon.detail, "stale");
    let at = b42_store::heartbeat::beat(&db.pool).await.unwrap();
    let v = load_board(&db.pool).await.unwrap();
    assert!(v.daemon.alive);
    assert_eq!(v.daemon.detail, at);
    db.exec("update daemon_heartbeat set at = now() - interval '11 seconds'")
        .await
        .unwrap();
    let v = load_board(&db.pool).await.unwrap();
    assert!(!v.daemon.alive);
    assert_eq!(v.daemon.detail, "stale");
    db.drop().await;
}

#[tokio::test]
async fn u5_steps_place_features_and_bugs_and_light_open_inbox_items() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    db.exec(
        "insert into inbox_items (kind, subject, title, options) values \
         ('intent', 'feature #21', 'gift wrapping', '{approve,drop}'), \
         ('exception', 'bug #16', 'x', '{retry,drop}')",
    )
    .await
    .unwrap();
    db.exec(
        "insert into features (repo_id, issue_number, title, state, inbox_item_id) \
         select r.id, n, 't', st, \
                case when n = 21 then (select id from inbox_items where subject = 'feature #21') end \
         from repos r, (values (25, 'idea'), (23, 'idea'), (21, 'shaped'), \
                               (20, 'planned'), (19, 'dropped')) v(n, st)",
    )
    .await
    .unwrap();
    run(&db, "feature", 23, "shape", "running").await;
    bug(&db, 17, "fixing").await;
    bug(&db, 18, "fixing").await;
    bug(&db, 14, "recorded").await;
    run(&db, "bug", 17, "fix", "running").await;
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state, resume_state, inbox_item_id) \
         select r.id, 16, 't', 'exception', 'red', i.id from repos r, inbox_items i \
         where i.subject = 'bug #16'",
    )
    .await
    .unwrap();
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state, updated_at) \
         select id, 3, 'old', 'done', now() - interval '2 days' from repos",
    )
    .await
    .unwrap();
    bug(&db, 10, "done").await;

    let v = load_steps(&db.pool).await.unwrap();
    assert_eq!(refs(line(&v.features, "idea")), ["demo F25"]);
    assert_eq!(refs(line(&v.features, "shape")), ["demo F23"]);
    assert_eq!(refs(line(&v.features, "T1")), ["demo F21"]);
    assert!(line(&v.features, "T1").needs_you());
    assert_eq!(refs(line(&v.features, "planned")), ["demo F20"]);
    assert!(!line(&v.features, "planned").needs_you());
    assert_eq!(refs(line(&v.bugs, "intake")), ["demo#14"]);
    assert_eq!(refs(line(&v.bugs, "fix")), ["demo#16", "demo#17"]);
    assert!(line(&v.bugs, "fix").needs_you());
    assert_eq!(refs(line(&v.bugs, "CI")), ["demo#18"]);
    assert_eq!(refs(line(&v.bugs, "shipped")), ["demo#10"]);
    db.drop().await;
}

#[tokio::test]
async fn u5_an_answered_inbox_item_no_longer_lights_its_step() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    db.exec(
        "insert into inbox_items (kind, subject, title, options, answer, answered_at) \
         values ('intent', 'feature #21', 't', '{approve}', 'approve', now())",
    )
    .await
    .unwrap();
    db.exec(
        "insert into features (repo_id, issue_number, title, state, inbox_item_id) \
         select r.id, 21, 't', 'shaped', i.id from repos r, inbox_items i",
    )
    .await
    .unwrap();
    let v = load_steps(&db.pool).await.unwrap();
    assert!(!line(&v.features, "T1").needs_you());
    assert_eq!(line(&v.features, "T1").items.len(), 1);
    db.drop().await;
}

#[tokio::test]
async fn u8_a_typed_into_run_is_marked_on_running_and_shipped() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    bug(&db, 17, "fixing").await;
    db.exec(
        "insert into step_runs (bug_id, step, input_hash, status, typed_into) \
         select id, 'fix', 'h1', 'running', true from bugs where issue_number = 17",
    )
    .await
    .unwrap();
    let v = load_board(&db.pool).await.unwrap();
    assert!(v.running[0].typed_into);
    let rows = b42_board::model::BoardView::rows(&v, b42_board::model::View::Running);
    assert!(rows[0].title.ends_with(" ✎"), "{}", rows[0].title);
    db.drop().await;
}

#[tokio::test]
async fn u9_plan_lists_features_with_their_stories_in_written_order_and_skips_dropped() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    db.exec(
        "insert into features (repo_id, issue_number, title, state) \
         select id, n, t, s from repos, (values \
           (20, 'VAT lines', 'planned'), (21, 'gift wrapping', 'shaped'), \
           (22, 'old idea', 'dropped')) v(n, t, s)",
    )
    .await
    .unwrap();
    db.exec(
        "insert into stories (feature_id, story_id, position, title, after, paths, spec, state) \
         select id, v.sid, v.pos, v.t, v.aft::text[], v.p::text[], 'spec', v.st \
         from features, (values \
           ('S2', 1, 'second', '{S1}', '{a,b,c}', 'waiting'), \
           ('S1', 0, 'first', '{}', '{a}', 'shipped')) v(sid, pos, t, aft, p, st) \
         where issue_number = 20",
    )
    .await
    .unwrap();
    let plan = load_plan(&db.pool).await.unwrap();
    let features: Vec<_> = plan.features().collect();
    let refs: Vec<_> = features.iter().map(|e| e.reference.as_str()).collect();
    assert_eq!(refs, ["demo F20", "demo F21"]);
    let vat = features[0];
    assert_eq!(
        (vat.title.as_str(), vat.state.as_str()),
        ("VAT lines", "planned")
    );
    let ids: Vec<_> = vat.stories.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["S1", "S2"], "stories.toml order, not insert order");
    assert_eq!(vat.stories[1].after, ["S1"]);
    assert_eq!(vat.stories[1].paths, 3);
    assert_eq!(vat.stories[0].state, "shipped");
    assert_eq!(vat.shipped(), 1);
    assert!(features[1].stories.is_empty());
    assert_eq!(
        plan.milestones.len(),
        1,
        "no milestone made yet: only the group no milestone"
    );
    assert_eq!(plan.milestones[0].id, None);
    db.drop().await;
}

#[tokio::test]
async fn u10_a_decision_item_shows_k_of_m_open_under_it() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    db.exec(
        "insert into inbox_items (kind, subject, title, options, repo_id) \
         select 'decision', 'PR #29', 'Q2: may the board chat act?', '{B,A,C}', id from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into decision_items \
         (inbox_item_id, repo_id, pr_number, path, q_id, open_count, total_count) \
         select i.id, i.repo_id, 29, 'docs/d.md', 'Q2', 2, 3 from inbox_items i",
    )
    .await
    .unwrap();
    let v = load_board(&db.pool).await.unwrap();
    let rows = v.rows(b42_board::View::Needs);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].reference, "PR #29");
    assert_eq!(rows[0].kind.as_deref(), Some("design decision"));
    assert_eq!(rows[0].sub, "2 of 3 open");
    let inbox = b42_board::db::load_inbox(&db.pool).await.unwrap();
    assert_eq!(inbox[0].options, ["B", "A", "C"]);
    db.drop().await;
}

#[tokio::test]
async fn perm_a_run_with_an_open_permission_item_is_blocked_and_the_item_needs_you() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    bug(&db, 17, "fixing").await;
    db.exec(
        "insert into step_runs (bug_id, step, input_hash, status) \
         select id, 'fix', 'h1', 'running' from bugs where issue_number = 17",
    )
    .await
    .unwrap();
    let run: i64 = sqlx::query_scalar("select id from step_runs")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let v = load_board(&db.pool).await.unwrap();
    assert!(!v.running[0].blocked);
    db.exec(&format!(
        "insert into inbox_items (kind, subject, title, options) \
         values ('permission', 'run {run}', 'Fix demo#17 asks: Bash ls', '{{allow,deny}}')"
    ))
    .await
    .unwrap();
    let v = load_board(&db.pool).await.unwrap();
    assert!(v.running[0].blocked);
    assert_eq!(v.needs_you.len(), 1);
    assert_eq!(v.needs_you[0].kind, "permission");
    let rows = b42_board::model::BoardView::rows(&v, b42_board::model::View::Running);
    assert!(rows[0].title.ends_with(" ⏸ asks you"), "{}", rows[0].title);
    assert_eq!(rows[0].icon, '⏸');
    // Answered: the run is running again.
    db.exec("update inbox_items set answer = 'allow'")
        .await
        .unwrap();
    assert!(!load_board(&db.pool).await.unwrap().running[0].blocked);
    db.drop().await;
}

#[tokio::test]
async fn sys33_the_prs_pane_lists_open_pull_requests_from_postgres_with_their_handoff() {
    use b42_board::prs::{Ci, Wait};
    let db = TestDb::migrated().await;
    seed(&db).await;
    // A feature at T1 with a brief, a bug whose fix step runs, a queued bug with a queue
    // entry, and three that are not open: no PR yet, merged, dropped.
    db.exec(
        "insert into features (repo_id, issue_number, title, state, pr_number, handoff, handoff_step) \
         select id, 21, 't', 'shaped', 22, '## State\nshaped\n', 'shape' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into features (repo_id, issue_number, title, state) select id, 23, 't', 'idea' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into features (repo_id, issue_number, title, state, pr_number) \
         select id, 20, 't', 'planned', 19 from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into features (repo_id, issue_number, title, state, pr_number) \
         select id, 24, 't', 'dropped', 25 from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state, pr_number) \
         select id, 17, 't', 'fixing', 30 from repos",
    )
    .await
    .unwrap();
    run(&db, "bug", 17, "fix", "running").await;
    db.exec(
        "insert into bugs (repo_id, issue_number, title, state, pr_number, green_ci_url, handoff, handoff_step) \
         select id, 19, 't', 'queued', 31, 'https://ci/green', '## Next\nmerge\n', 'fix' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into queue_entries (repo_id, pr_number, branch, state) \
         select id, 31, 'bug/19', 'queued' from repos",
    )
    .await
    .unwrap();
    bug(&db, 10, "done").await;

    let v = load_prs(&db.pool).await.unwrap();
    let got: Vec<_> = v
        .rows
        .iter()
        .map(|r| {
            (
                r.number,
                r.reference.as_str(),
                r.step.as_str(),
                r.wait,
                r.ci,
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (22, "demo F21", "T1", Wait::Owner("T1"), Ci::None),
            (30, "demo#17", "fix", Wait::Step, Ci::None),
            (31, "demo#19", "queue", Wait::Queue, Ci::Green),
        ]
    );
    assert_eq!(v.rows[0].handoff, "## State\nshaped\n");
    assert_eq!(v.rows[0].handoff_step.as_deref(), Some("shape"));
    assert_eq!(v.rows[2].handoff_step.as_deref(), Some("fix"));
    db.drop().await;
}

#[tokio::test]
async fn sys42_the_feature_pane_reads_steps_stories_and_the_dag_from_postgres() {
    use b42_board::db::{load_feature, resolve_feature};
    let db = TestDb::migrated().await;
    seed(&db).await;
    db.exec(
        "insert into features (repo_id, issue_number, title, state) \
         select id, 4, 'Payment terms', 'building' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into stories (feature_id, story_id, position, title, after, paths, spec, state, \
                             pr_number) \
         select id, v.sid, v.pos, v.t, v.aft::text[], '{x.rs}', 'the spec of ' || v.sid, \
                v.st, v.pr \
         from features, (values \
           ('c', 2, 'printout', '{a,b}', 'waiting', null::int), \
           ('a', 0, 'due date', '{}', 'shipped', 12), \
           ('b', 1, 'discount', '{}', 'building', null::int)) v(sid, pos, t, aft, st, pr) \
         where issue_number = 4",
    )
    .await
    .unwrap();
    let id = resolve_feature(&db.pool, 4, None).await.unwrap();
    assert_eq!(
        resolve_feature(&db.pool, 4, Some("o/demo")).await.unwrap(),
        id
    );
    assert!(resolve_feature(&db.pool, 4, Some("o/other")).await.is_err());
    assert!(resolve_feature(&db.pool, 99, None).await.is_err());
    let v = load_feature(&db.pool, id).await.unwrap();
    assert_eq!(
        (v.reference.as_str(), v.state.as_str(), v.step.as_deref()),
        ("demo F4", "building", Some("building"))
    );
    let ids: Vec<_> = v.stories.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c"], "stories.toml order");
    assert_eq!(v.stories[0].pr, Some(12));
    assert_eq!(v.stories[2].after, ["a", "b"]);
    assert_eq!(v.spec_stories()[0].spec, "the spec of b");
    assert!(v.stories[1].handoffs.is_empty());
    db.drop().await;
}

#[tokio::test]
async fn sys42_the_board_has_one_line_per_building_feature_and_none_per_story_run() {
    let db = TestDb::migrated().await;
    seed(&db).await;
    db.exec(
        "insert into features (repo_id, issue_number, title, state) \
         select id, 4, 'Payment terms', 'building' from repos",
    )
    .await
    .unwrap();
    db.exec(
        "insert into stories (feature_id, story_id, position, title, after, paths, spec, state) \
         select id, v.sid, v.pos, 't', '{}', '{x.rs}', 's', v.st from features, (values \
           ('a', 0, 'shipped'), ('b', 1, 'testing'), ('c', 2, 'building')) v(sid, pos, st) \
         where issue_number = 4",
    )
    .await
    .unwrap();
    db.exec(
        "insert into step_runs (feature_id, story_id, step, input_hash, status) \
         select id, 'b', 'test', 'h-b', 'running' from features where issue_number = 4",
    )
    .await
    .unwrap();
    let b = load_board(&db.pool).await.unwrap();
    assert_eq!(b.running.len(), 1, "{:?}", b.running);
    let r = &b.running[0];
    assert_eq!(
        (r.reference.as_str(), r.step.as_str(), r.run_id),
        ("demo F4", "building", None)
    );
    assert_eq!(r.note, "1 of 3 shipped, 2 running");

    // SYS-60: a story's run and exception item name the story, an acceptance the feature.
    db.exec(
        "insert into inbox_items (kind, subject, title, options) values \
         ('exception', 'feature #4 story b', 't', array['retry']), \
         ('exception', 'feature #4 acceptance', 't', array['retry'])",
    )
    .await
    .unwrap();
    db.exec(
        "update stories set inbox_item_id = (select id from inbox_items \
         where subject = 'feature #4 story b') where story_id = 'b'",
    )
    .await
    .unwrap();
    db.exec(
        "insert into accepts (feature_id, inbox_item_id) select f.id, i.id from features f, \
         inbox_items i where f.issue_number = 4 and i.subject = 'feature #4 acceptance'",
    )
    .await
    .unwrap();
    let refs: Vec<_> = load_inbox(&db.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|i| i.reference)
        .collect();
    assert_eq!(refs, ["demo F4.2", "demo F4"]);
    let cost = load_cost(&db.pool).await.unwrap();
    assert!(
        cost.runs[0].task.starts_with("demo F4.2 "),
        "{:?}",
        cost.runs[0]
    );
    db.drop().await;
}
