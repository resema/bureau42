//! `b42 milestone report <number>` through the built binary over seeded rows, one private schema
//! per test (G4 B7: the Demo bar of design section 4).

use b42_testdb::TestSchema;
use sqlx::PgPool;
use std::process::Command;

/// `at(m)` is `m` minutes after the start of the run, which was an hour ago.
fn at(m: f64) -> String {
    format!(
        "now() - interval '60 minutes' + interval '{} seconds'",
        (m * 60.0) as i64
    )
}

struct Env {
    pool: PgPool,
    schema: TestSchema,
}

impl Env {
    async fn new() -> Env {
        let schema = TestSchema::create("mreport").await;
        let pool = b42_store::connect(&schema.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        Env { pool, schema }
    }

    async fn exec(&self, sql: &str) {
        sqlx::query(sql).execute(&self.pool).await.unwrap();
    }

    fn report(&self) -> String {
        let o = Command::new(env!("CARGO_BIN_EXE_b42"))
            .args(["milestone", "report", "M1"])
            .env("B42_DATABASE_URL", &self.schema.url)
            .output()
            .unwrap();
        assert!(o.status.success(), "{o:?}");
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    async fn drop(self) {
        self.pool.close().await;
        drop(self.schema);
    }

    /// A closed milestone with features 3 and 4, built at minute 10, accepted at minutes 15 and
    /// 16 by one Accept run each, closed at minute 17.
    async fn accepted(&self) {
        self.exec("insert into repos (name, github) values ('demo', 'o/demo')")
            .await;
        self.exec(&format!(
            "insert into milestones (name, demo, state, closed_at, first_closed_at)
             values ('m', 'd', 'closed', {0}, {0})",
            at(17.0)
        ))
        .await;
        for (id, issue, accepted) in [(1, 3, 15.0), (2, 4, 16.0)] {
            self.exec(&format!(
                "insert into features (repo_id, issue_number, title, state, milestone_id,
                                       created_at, built_at)
                 values (1, {issue}, 'f{issue}', 'accepted', 1, {}, {})",
                at(0.0),
                at(10.0)
            ))
            .await;
            self.exec(&format!(
                "insert into accepts (feature_id, state, accepted_at)
                 values ({id}, 'accepted', {})",
                at(accepted)
            ))
            .await;
            self.exec(&format!(
                "insert into step_runs (feature_id, step, input_hash, status, plan_usage)
                 values ({id}, 'accept', 'h', 'succeeded', 0.1)"
            ))
            .await;
        }
    }

    /// The break at minute 20, its bug 5 minutes later, fixed at minute 40; the milestone
    /// reopened at 21 and closed again at 41.
    async fn broken_and_fixed(&self) {
        self.exec(&format!(
            "insert into queue_entries (repo_id, pr_number, branch, state, updated_at)
             values (1, 0, 'demo/break', 'merged', {})",
            at(20.0)
        ))
        .await;
        self.bug(9, 25.0).await;
        self.exec(&format!(
            "update milestones set reopened_at = {}, closed_at = {}",
            at(21.0),
            at(41.0)
        ))
        .await;
    }

    /// The monitor's find at minute `found` and its bug, fixed at minute 40.
    async fn bug(&self, issue: i32, found: f64) {
        self.exec("insert into monitor (repo_id) values (1) on conflict do nothing")
            .await;
        self.exec(&format!(
            "insert into monitor_bugs (feature_id, issue_number, test, opened_at, closed_at)
             values (2, {issue}, 'tests/acceptance/4/test_a.py::t', {}, {})",
            at(found),
            at(40.0)
        ))
        .await;
        self.exec(&format!(
            "insert into bugs (repo_id, issue_number, title, body, state, created_at, updated_at)
             values (1, {issue}, 't', 'red', 'done', {}, {})",
            at(found),
            at(40.0)
        ))
        .await;
    }

    async fn item(&self, subject: &str, kind: &str, minute: f64) {
        self.exec(&format!(
            "insert into inbox_items (kind, subject, title, options, answer, created_at, answered_at)
             values ('{kind}', '{subject}', 't', '{{ok}}', 'ok', {0}, {0})",
            at(minute)
        ))
        .await;
    }
}

fn line<'a>(text: &'a str, name: &str) -> &'a str {
    text.lines()
        .find(|l| l.contains(name) && (l.starts_with(['P', 'F', 'n'])))
        .unwrap_or_else(|| panic!("no `{name}` in:\n{text}"))
}

#[tokio::test]
async fn a_full_run_passes_every_measured_item_and_is_not_called_met() {
    let env = Env::new().await;
    env.accepted().await;
    // Before `built`: an intent answer of G2, not a touch of this bar.
    env.item("feature #3", "intent", 2.0).await;
    let t = env.report();
    // Before the break there is nothing to measure for the monitor.
    assert!(line(&t, "two features").starts_with("PASS"), "{t}");
    assert!(line(&t, "zero touches").starts_with("PASS"), "{t}");
    assert!(t.starts_with("milestone M1 m\n"), "{t}");
    assert!(t.contains("  F3 [accepted] f3"), "{t}");
    assert!(line(&t, "Accept cost").starts_with("PASS"), "{t}");
    assert!(line(&t, "Accept takes").starts_with("PASS"), "{t}");
    assert!(line(&t, "milestone closed").starts_with("PASS"), "{t}");
    assert!(line(&t, "seeded break").starts_with("not measured"), "{t}");
    assert!(
        line(&t, "milestone open while").starts_with("not measured"),
        "{t}"
    );
    assert!(t.contains("1 earlier item(s) not counted"), "{t}");
    assert!(t.contains("not counted: feature #3 [intent]"), "{t}");
    assert!(t.contains("Demo bar: not shown (3 not measured)."), "{t}");

    env.broken_and_fixed().await;
    let t = env.report();
    assert!(line(&t, "seeded break").starts_with("PASS"), "{t}");
    assert!(
        line(&t, "seeded break").contains("1 bug(s), 0 duplicate(s)"),
        "{t}"
    );
    assert!(line(&t, "milestone open while").starts_with("PASS"), "{t}");
    // The first close stays on record through the reopening.
    assert!(line(&t, "milestone closed").starts_with("PASS"), "{t}");
    assert!(line(&t, "Plan tab").starts_with("not measured"), "{t}");
    assert!(t.contains("Demo bar: not shown (1 not measured)."), "{t}");
    assert!(!t.contains("Demo bar: met"), "{t}");
    env.drop().await;
}

#[tokio::test]
async fn touches_cost_time_and_duplicates_fail() {
    let env = Env::new().await;
    env.accepted().await;
    env.broken_and_fixed().await;
    env.bug(10, 30.0).await;
    // The Accept step's own bug is not the monitor's find.
    env.exec("insert into bugs (repo_id, issue_number, title, state) values (1, 11, 't', 'done')")
        .await;
    env.exec("update accepts set red_rounds = 1, bug_issues = '{11}' where feature_id = 2")
        .await;
    // After `built`: a permission prompt of an Accept run, and an answer for the monitor bug.
    env.item("run 1", "permission", 12.0).await;
    env.item("bug #9", "exception", 30.0).await;
    env.exec("update step_runs set plan_usage = 0.21 where id = 1")
        .await;
    env.exec(&format!(
        "update accepts set accepted_at = {} where feature_id = 2",
        at(35.0)
    ))
    .await;
    let t = env.report();
    assert!(
        line(&t, "zero touches").contains("2 answered, 0 open"),
        "{t}"
    );
    for name in [
        "zero touches",
        "Accept cost",
        "Accept takes",
        "seeded break",
    ] {
        assert!(line(&t, name).starts_with("FAIL"), "{name}: {t}");
    }
    assert!(
        line(&t, "seeded break").contains("2 bug(s), 1 duplicate(s)"),
        "{t}"
    );
    assert!(line(&t, "milestone open while").starts_with("FAIL"), "{t}");
    assert!(t.contains("(accept: accepted, 1 red round(s))"), "{t}");
    assert!(t.contains("Demo bar: NOT met"), "{t}");
    env.drop().await;
}

#[tokio::test]
async fn unmeasured_cost_and_a_missing_bug() {
    let env = Env::new().await;
    env.accepted().await;
    env.exec("update step_runs set plan_usage = null where id = 1")
        .await;
    env.exec(&format!(
        "insert into queue_entries (repo_id, pr_number, branch, state, updated_at)
         values (1, 0, 'demo/break', 'merged', {})",
        at(20.0)
    ))
    .await;
    let t = env.report();
    assert!(line(&t, "Accept cost").starts_with("not measured"), "{t}");
    assert!(line(&t, "seeded break").starts_with("not measured"), "{t}");
    // With the monitor on record, no bug after 15 minutes is a miss.
    env.exec("insert into monitor (repo_id) values (1)").await;
    let again = env.report();
    assert!(line(&again, "seeded break").starts_with("FAIL"), "{again}");
    assert!(
        line(&t, "milestone open while").starts_with("not measured"),
        "{t}"
    );
    env.drop().await;
}
