//! What "shipped today" holds, shared by the status line and the board: the bugs that reached
//! `done` today and the stories in state `shipped` with a `shipped_at` of today.

use sqlx::PgPool;

/// SQL condition: the row of `bugs` called `b` was done today.
pub fn bug_today(b: &str) -> String {
    format!("{b}.state = 'done' and {b}.updated_at >= date_trunc('day', now())")
}

/// SQL condition: the row of `stories` called `t` shipped today.
pub fn story_today(t: &str) -> String {
    format!("{t}.state = 'shipped' and {t}.shipped_at >= date_trunc('day', now())")
}

/// Plan usage of every step run of today's shipped bugs and stories, in pu.
pub async fn cost(pool: &PgPool) -> sqlx::Result<f64> {
    sqlx::query_scalar(&format!(
        "select coalesce(sum(r.plan_usage), 0)::float8 from step_runs r \
         where exists (select 1 from bugs b where b.id = r.bug_id and {bug}) \
            or exists (select 1 from stories t where t.feature_id = r.feature_id \
                       and t.story_id = r.story_id and {story})",
        bug = bug_today("b"),
        story = story_today("t"),
    ))
    .fetch_one(pool)
    .await
}
