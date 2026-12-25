//! `b42 feature report <issue>` through the built binary over fixture rows, one private schema
//! per test (G3 B6: the Demo bar).

use sqlx::{Executor, PgPool, postgres::PgPoolOptions};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn base_url() -> String {
    std::env::var("B42_TEST_DATABASE_URL")
        .expect("B42_TEST_DATABASE_URL must point at a Postgres test database")
}

struct Env {
    admin: PgPool,
    pool: PgPool,
    schema: String,
    url: String,
}

impl Env {
    async fn new() -> Env {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let schema = format!("t_report_{}_{}", std::process::id(), n);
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
        let pool = b42_store::connect(&url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        Env {
            admin,
            pool,
            schema,
            url,
        }
    }

    fn report(&self, issue: i32) -> (bool, String) {
        let o = Command::new(env!("CARGO_BIN_EXE_b42"))
            .args(["feature", "report", &issue.to_string()])
            .env("B42_DATABASE_URL", &self.url)
            .output()
            .unwrap();
        let text =
            String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
        (o.status.success(), text)
    }

    async fn drop(self) {
        self.pool.close().await;
        self.admin
            .execute(format!("drop schema {} cascade", self.schema).as_str())
            .await
            .unwrap();
    }

    async fn exec(&self, sql: &str) {
        sqlx::query(sql).execute(&self.pool).await.unwrap();
    }

    /// Feature 3 with stories a, b (parallel) and c (after both); `T0` is the design PR merge,
    /// `at(m)` is T0 plus m minutes. `built_min` is when it turned `built`, if it did.
    async fn feature(&self, built_min: Option<i32>) {
        let t0 = "now() - interval '60 minutes'";
        self.exec("insert into repos (name, github) values ('demo', 'o/demo')")
            .await;
        let state = if built_min.is_some() {
            "built"
        } else {
            "building"
        };
        let updated = built_min.map_or("now()".to_string(), |m| {
            format!("{t0} + interval '{m} minutes'")
        });
        self.exec(&format!(
            "insert into features (repo_id, issue_number, title, state, queue_entry_id, updated_at)
             select id, 3, 'Export as CSV', '{state}', 1, {updated} from repos"
        ))
        .await;
        self.exec(&format!(
            "insert into queue_entries (repo_id, pr_number, branch, state, updated_at)
             select id, 5, 'feature/3', 'merged', {t0} from repos"
        ))
        .await;
        for (i, (id, after, a, b)) in [
            ("a", "{}", 1, 20),
            ("b", "{}", 1, 22),
            ("c", "{a,b}", 24, 34),
        ]
        .into_iter()
        .enumerate()
        {
            self.exec(&format!(
                "insert into stories (feature_id, story_id, position, title, after, paths, spec, state, started_at, shipped_at)
                 values (1, '{id}', {i}, '{id}', '{after}', '{{src/**}}', 's', 'shipped',
                         {t0} + interval '{a} minutes', {t0} + interval '{b} minutes')"
            ))
            .await;
        }
    }

    async fn run(&self, story: &str, step: &str, from: i32, to: i32, pu: f64, status: &str) {
        self.exec(&format!(
            "insert into step_runs (feature_id, story_id, step, input_hash, status, plan_usage, started_at, ended_at)
             values (1, '{story}', '{step}', '{story}{step}{from}', '{status}', {pu},
                     now() - interval '60 minutes' + interval '{from} minutes',
                     now() - interval '60 minutes' + interval '{to} minutes')"
        ))
        .await;
    }

    async fn runs(&self) {
        // a and b overlap (1-5 and 2-6); c starts after both.
        self.run("a", "test", 1, 3, 0.07, "succeeded").await;
        self.run("b", "test", 2, 4, 0.07, "succeeded").await;
        self.run("a", "build", 5, 8, 0.09, "succeeded").await;
        self.run("b", "build", 6, 9, 0.09, "succeeded").await;
        self.run("c", "test", 24, 26, 0.07, "succeeded").await;
        self.run("c", "build", 27, 30, 0.09, "succeeded").await;
    }
}

#[tokio::test]
async fn b6_report_a_run_that_meets_the_bar() {
    let e = Env::new().await;
    e.feature(Some(35)).await;
    e.runs().await;
    // An answer from before `planned` (G2's T1) is not a touch of the bar.
    e.exec(
        "insert into inbox_items (kind, subject, title, options, answer, answered_at)
         values ('intent', 'feature #3', 'T1', '{yes,no}', 'yes', now() - interval '3 hours')",
    )
    .await;
    let (ok, out) = e.report(3);
    assert!(ok, "{out}");
    assert!(out.contains("planned to built: 35.0 min"), "{out}");
    assert!(out.contains("0.480 pu"), "{out}");
    assert!(
        out.contains("at once: 2 stories with a run at once"),
        "{out}"
    );
    assert!(
        out.contains("PASS  zero touches  (0 answered, 0 open)"),
        "{out}"
    );
    assert!(
        out.contains("PASS  three stories shipped  (3 of 3 shipped)"),
        "{out}"
    );
    assert!(out.contains("Demo bar: met."), "{out}");
    assert!(!out.contains("FAIL"), "{out}");
    e.drop().await;
}

#[tokio::test]
async fn b6_report_a_touch_a_miss_and_a_run_in_a_row_fail_openly() {
    let e = Env::new().await;
    // Built after 50 minutes; the stories run one after the other; a has one Rebase run (the
    // Resolve step is B3's); the owner answered an exception of story b and a permission prompt of
    // a run of story c.
    e.feature(Some(50)).await;
    e.run("a", "test", 1, 3, 0.07, "succeeded").await;
    e.run("a", "build", 4, 8, 0.09, "failed").await;
    e.run("a", "rebase", 9, 10, 0.1, "succeeded").await;
    e.run("b", "test", 12, 14, 0.07, "succeeded").await;
    e.run("c", "build", 30, 40, 0.7, "succeeded").await;
    e.exec(
        "insert into inbox_items (kind, subject, title, options, answer, answered_at)
         values ('exception', 'feature #3 story b', 'b stopped', '{retry,drop}', 'retry', now() - interval '30 minutes')",
    )
    .await;
    e.exec(
        "insert into inbox_items (kind, subject, title, options, answer, answered_at)
         select 'permission', 'run ' || max(id), 'Bash(git push)?', '{allow,deny}', 'allow', now() - interval '15 minutes'
         from step_runs where story_id = 'c'",
    )
    .await;
    e.exec(
        "insert into inbox_items (kind, subject, title, options, created_at)
         values ('exception', 'feature #3 story c', 'c stopped', '{retry,drop}',
                 now() - interval '20 minutes')",
    )
    .await;
    let (ok, out) = e.report(3);
    assert!(ok, "{out}");
    assert!(out.contains("planned to built: 50.0 min"), "{out}");
    assert!(
        out.contains("FAIL  at least two stories at once  (1 story(s)"),
        "{out}"
    );
    assert!(
        out.contains("FAIL  zero touches  (2 answered, 1 open)"),
        "{out}"
    );
    assert!(
        out.contains("FAIL  at most 45 minutes planned to built  (50.0 min)"),
        "{out}"
    );
    assert!(
        out.contains("FAIL  at most 1.0 pu planned to built  (1.030 pu)"),
        "{out}"
    );
    assert!(out.contains("[permission] Bash(git push)?"), "{out}");
    assert!(out.contains("propose changing the bar openly"), "{out}");
    // The story table counts the failed Build and the Resolve run of a.
    let a = out.lines().find(|l| l.starts_with("a ")).unwrap();
    assert!(a.contains("1x 0.090pu") && a.contains("1x 0.100pu"), "{a}");
    let b = out.lines().find(|l| l.starts_with("b ")).unwrap();
    assert!(b.trim_end().contains(" 1 "), "exception count of b: {b}");
    e.drop().await;
}

#[tokio::test]
async fn b6_report_a_feature_still_building_is_not_met() {
    let e = Env::new().await;
    e.feature(None).await;
    e.exec("update stories set state = 'building', shipped_at = null where story_id = 'c'")
        .await;
    e.run("c", "build", 27, 30, 0.09, "running").await;
    let (ok, out) = e.report(3);
    assert!(ok, "{out}");
    assert!(out.contains("built:   not yet"), "{out}");
    assert!(
        out.contains("FAIL  feature reached built  (state building)"),
        "{out}"
    );
    assert!(out.contains("(1 run(s) still running)"), "{out}");
    e.drop().await;
}

#[tokio::test]
async fn b6_report_an_accepted_feature_is_measured_to_built() {
    let e = Env::new().await;
    e.feature(Some(35)).await;
    e.runs().await;
    // Accept ran after `built` and moved the feature on, which also moved `updated_at`.
    e.exec(
        "update features set state = 'accepted', updated_at = now(),
                built_at = now() - interval '25 minutes'",
    )
    .await;
    e.exec(
        "insert into step_runs (feature_id, step, input_hash, status, plan_usage, started_at, ended_at)
         values (1, 'accept', 'accept', 'succeeded', 0.6,
                 now() - interval '20 minutes', now() - interval '15 minutes')",
    )
    .await;
    let (ok, out) = e.report(3);
    assert!(ok, "{out}");
    assert!(out.contains("state: accepted"), "{out}");
    assert!(
        out.contains("planned to built: 35.0 min   plan usage: 0.480 pu"),
        "{out}"
    );
    assert!(out.contains("after built: accept 1x 0.600 pu"), "{out}");
    assert!(
        out.contains("PASS  feature reached built  (state accepted)"),
        "{out}"
    );
    assert!(out.contains("Demo bar: met."), "{out}");
    e.drop().await;
}

#[tokio::test]
async fn b6_report_answers_after_built_are_not_touches() {
    let e = Env::new().await;
    e.feature(Some(35)).await;
    e.runs().await;
    e.exec("update features set state = 'accepted', built_at = now() - interval '25 minutes'")
        .await;
    // Raised and answered after `built`, and one raised after it that is still open.
    e.exec(
        "insert into inbox_items (kind, subject, title, options, answer, answered_at, created_at)
         values ('exception', 'feature #3', 'accept stopped', '{retry,drop}', 'retry',
                 now() - interval '10 minutes', now() - interval '12 minutes'),
                ('exception', 'feature #3', 'accept stopped again', '{retry,drop}', null,
                 null, now() - interval '5 minutes')",
    )
    .await;
    let (ok, out) = e.report(3);
    assert!(ok, "{out}");
    assert!(
        out.contains("PASS  zero touches  (0 answered, 0 open)"),
        "{out}"
    );
    assert!(
        out.contains("after built: 1 answered, 1 open Inbox item(s), not counted as touches"),
        "{out}"
    );
    assert!(out.contains("[exception] accept stopped again"), "{out}");
    assert!(out.contains("Demo bar: met."), "{out}");
    // One answered before `built` counts, and only that one.
    e.exec(
        "insert into inbox_items (kind, subject, title, options, answer, answered_at)
         values ('exception', 'feature #3 story a', 'a stopped', '{retry,drop}', 'retry',
                 now() - interval '40 minutes')",
    )
    .await;
    let (ok, out) = e.report(3);
    assert!(ok, "{out}");
    assert!(
        out.contains("FAIL  zero touches  (1 answered, 0 open)"),
        "{out}"
    );
    assert!(
        out.contains("touches: 1 answered from planned to built"),
        "{out}"
    );
    e.drop().await;
}

#[tokio::test]
async fn b6_report_unknown_feature_is_refused() {
    let e = Env::new().await;
    let (ok, out) = e.report(99);
    assert!(!ok);
    assert!(out.contains("no feature with issue number 99"), "{out}");
    e.drop().await;
}
