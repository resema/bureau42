//! Reads the two views from Postgres (SYS-28). Read-only: nothing here
//! writes. The state-to-step mapping lives in [`crate::steps`].

use crate::inbox::InboxItem;
use crate::model::{BoardView, DaemonStatus, NeedsYou, Running, Shipped};
use crate::plan::{Epic, PlanView, Story};
use crate::prs::{self, PrInput, PrKind, PrsView};
use crate::steps::{self, BugRow, FeatureRow, StepsView};
use sqlx::{PgPool, Row};

/// The panel's data, as of now.
pub async fn load_board(pool: &PgPool) -> anyhow::Result<BoardView> {
    Ok(BoardView {
        needs_you: needs_you(pool).await?,
        running: running(pool).await?,
        shipped_today: shipped_today(pool).await?,
        shipped_cost_pu: shipped_cost(pool).await?,
        daemon: daemon(pool).await?,
    })
}

/// The open inbox items with their bodies, in the Inbox order.
pub async fn load_inbox(pool: &PgPool) -> anyhow::Result<Vec<InboxItem>> {
    let rows = sqlx::query(
        "select i.id, i.kind, i.title, i.body, i.options, \
                coalesce(rb.name || '#' || b.issue_number, rf.name || '#' || f.issue_number, \
                         i.subject) as reference, \
                extract(epoch from now() - i.created_at)::float8 as age \
         from inbox_items i \
         left join bugs b on b.inbox_item_id = i.id \
         left join repos rb on rb.id = b.repo_id \
         left join features f on f.inbox_item_id = i.id \
         left join repos rf on rf.id = f.repo_id \
         where i.answer is null \
         order by case i.kind when 'intent' then 0 when 'cut' then 1 \
                  when 'exception' then 2 else 3 end, i.id",
    )
    .fetch_all(pool)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(InboxItem {
                id: r.try_get("id")?,
                reference: r.try_get("reference")?,
                kind: r.try_get("kind")?,
                title: r.try_get("title")?,
                body: r.try_get("body")?,
                options: r.try_get("options")?,
                age_secs: secs(r.try_get("age")?),
            })
        })
        .collect()
}

/// The features as epics with their slices as stories, as of now. A dropped
/// feature is not shown.
pub async fn load_plan(pool: &PgPool) -> anyhow::Result<PlanView> {
    let features = sqlx::query(
        "select f.id, r.name || '#' || f.issue_number as reference, f.title, f.state \
         from features f join repos r on r.id = f.repo_id \
         where f.state <> 'dropped' order by f.issue_number, f.id",
    )
    .fetch_all(pool)
    .await?;
    let slices = sqlx::query(
        "select feature_id, slice_id, title, after, cardinality(paths) as paths, state \
         from slices order by feature_id, position",
    )
    .fetch_all(pool)
    .await?;
    let mut epics = Vec::new();
    for f in &features {
        let id: i64 = f.try_get("id")?;
        let mut stories = Vec::new();
        for s in slices
            .iter()
            .filter(|s| s.get::<i64, _>("feature_id") == id)
        {
            stories.push(Story {
                id: s.try_get("slice_id")?,
                title: s.try_get("title")?,
                after: s.try_get("after")?,
                paths: s.try_get::<i32, _>("paths")?.max(0) as usize,
                state: s.try_get("state")?,
            });
        }
        epics.push(Epic {
            reference: f.try_get("reference")?,
            title: f.try_get("title")?,
            state: f.try_get("state")?,
            stories,
        });
    }
    Ok(PlanView { epics })
}

/// Both lanes, as of now.
pub async fn load_steps(pool: &PgPool) -> anyhow::Result<StepsView> {
    let features = sqlx::query(
        "select r.name || '#' || f.issue_number as reference, f.state, f.resume_state, \
                exists (select 1 from step_runs s where s.feature_id = f.id \
                        and s.step = 'shape' and s.status = 'running') as shape_running, \
                exists (select 1 from inbox_items i where i.id = f.inbox_item_id \
                        and i.answer is null) as needs_you \
         from features f join repos r on r.id = f.repo_id \
         order by f.issue_number",
    )
    .fetch_all(pool)
    .await?;
    let bugs = sqlx::query(
        "select r.name || '#' || b.issue_number as reference, b.state, b.resume_state, \
                exists (select 1 from step_runs s where s.bug_id = b.id \
                        and s.step = 'fix' and s.status = 'running') as fix_running, \
                exists (select 1 from inbox_items i where i.id = b.inbox_item_id \
                        and i.answer is null) as needs_you \
         from bugs b join repos r on r.id = b.repo_id \
         where b.state <> 'done' or b.updated_at >= date_trunc('day', now()) \
         order by b.issue_number",
    )
    .fetch_all(pool)
    .await?;
    let features: Vec<FeatureRow> = features
        .iter()
        .map(|r| {
            Ok::<_, sqlx::Error>(FeatureRow {
                reference: r.try_get("reference")?,
                state: r.try_get("state")?,
                resume_state: r.try_get("resume_state")?,
                shape_running: r.try_get("shape_running")?,
                needs_you: r.try_get("needs_you")?,
            })
        })
        .collect::<Result<_, _>>()?;
    let bugs: Vec<BugRow> = bugs
        .iter()
        .map(|r| {
            Ok::<_, sqlx::Error>(BugRow {
                reference: r.try_get("reference")?,
                state: r.try_get("state")?,
                resume_state: r.try_get("resume_state")?,
                fix_running: r.try_get("fix_running")?,
                needs_you: r.try_get("needs_you")?,
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(steps::build(&features, &bugs))
}

/// The open pull requests: features and bugs that have one and are not over, with the newest
/// handoff of each. Postgres only; the CI column comes from the merge queue's entry (see
/// [`crate::prs`]).
pub async fn load_prs(pool: &PgPool) -> anyhow::Result<PrsView> {
    let mut inputs = Vec::new();
    for (kind, table, running, extra, done) in [
        (
            PrKind::Feature,
            "features",
            "s.feature_id = x.id",
            "false",
            "x.state not in ('planned', 'dropped')",
        ),
        (
            PrKind::Bug,
            "bugs",
            "s.bug_id = x.id",
            "x.green_ci_url is not null",
            "x.state <> 'done'",
        ),
    ] {
        let rows = sqlx::query(&format!(
            "select r.name || '#' || x.issue_number as reference, x.pr_number, x.state, \
                    x.resume_state, x.handoff, x.handoff_step, {extra} as green, \
                    (select s.step from step_runs s where {running} and s.status = 'running' \
                     order by s.id desc limit 1) as running_step, \
                    (select q.state from queue_entries q where q.repo_id = x.repo_id \
                     and q.pr_number = x.pr_number order by q.id desc limit 1) as queue_state \
             from {table} x join repos r on r.id = x.repo_id \
             where x.pr_number is not null and {done} \
             order by x.pr_number"
        ))
        .fetch_all(pool)
        .await?;
        for r in &rows {
            inputs.push(PrInput {
                kind,
                number: r.try_get("pr_number")?,
                reference: r.try_get("reference")?,
                state: r.try_get("state")?,
                resume_state: r.try_get("resume_state")?,
                running_step: r.try_get("running_step")?,
                queue_state: r.try_get("queue_state")?,
                green: r.try_get("green")?,
                handoff: r.try_get("handoff")?,
                handoff_step: r.try_get("handoff_step")?,
            });
        }
    }
    Ok(prs::build(&inputs))
}

/// Open inbox items; the reference comes from the bug or feature that holds
/// the item, else from the item's own subject.
async fn needs_you(pool: &PgPool) -> anyhow::Result<Vec<NeedsYou>> {
    let rows = sqlx::query(
        "select i.id, i.kind, i.title, i.options, \
                coalesce(rb.name || '#' || b.issue_number, rf.name || '#' || f.issue_number, \
                         i.subject) as reference, \
                extract(epoch from now() - i.created_at)::float8 as age, \
                case when di.inbox_item_id is not null \
                     then di.open_count || ' of ' || di.total_count || ' open' end as detail \
         from inbox_items i \
         left join decision_items di on di.inbox_item_id = i.id \
         left join bugs b on b.inbox_item_id = i.id \
         left join repos rb on rb.id = b.repo_id \
         left join features f on f.inbox_item_id = i.id \
         left join repos rf on rf.id = f.repo_id \
         where i.answer is null \
         order by case i.kind when 'intent' then 0 when 'cut' then 1 \
                  when 'exception' then 2 else 3 end, i.id",
    )
    .fetch_all(pool)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(NeedsYou {
                id: r.try_get("id")?,
                reference: r.try_get("reference")?,
                kind: r.try_get("kind")?,
                title: r.try_get("title")?,
                options: r.try_get("options")?,
                age_secs: secs(r.try_get("age")?),
                detail: r.try_get("detail")?,
            })
        })
        .collect()
}

fn secs(f: f64) -> u64 {
    f.max(0.0) as u64
}

/// Running step runs, then waits: a bug whose CI is awaited (reproducing or
/// fixing with no run) and the open merge-queue entries.
async fn running(pool: &PgPool) -> anyhow::Result<Vec<Running>> {
    let mut out = Vec::new();
    let runs = sqlx::query(
        "select s.id, s.step, \
                coalesce(rb.name || '#' || b.issue_number, rf.name || '#' || f.issue_number) \
                    as reference, \
                coalesce(f.title, '') as note, \
                extract(epoch from now() - s.started_at)::float8 as elapsed, \
                s.plan_usage::float8 as cost, s.typed_into, \
                exists (select 1 from inbox_items i where i.kind = 'permission' \
                        and i.answer is null and i.subject = 'run ' || s.id) as blocked \
         from step_runs s \
         left join bugs b on b.id = s.bug_id \
         left join repos rb on rb.id = b.repo_id \
         left join features f on f.id = s.feature_id \
         left join repos rf on rf.id = f.repo_id \
         where s.status = 'running' order by s.started_at desc, s.id desc",
    )
    .fetch_all(pool)
    .await?;
    for r in &runs {
        out.push(Running {
            reference: r
                .try_get::<Option<String>, _>("reference")?
                .unwrap_or_default(),
            step: r.try_get("step")?,
            run_id: Some(r.try_get("id")?),
            elapsed_secs: secs(r.try_get("elapsed")?),
            cost_pu: r.try_get("cost")?,
            // A feature run names the idea; a bug run needs no note.
            note: r.try_get("note")?,
            typed_into: r.try_get("typed_into")?,
            blocked: r.try_get("blocked")?,
        });
    }
    let waits = sqlx::query(
        "select r.name || '#' || b.issue_number as reference, \
                coalesce(b.green_sha, b.red_sha, '') as sha, \
                extract(epoch from now() - b.updated_at)::float8 as waited \
         from bugs b join repos r on r.id = b.repo_id \
         where b.state in ('reproducing', 'fixing') \
           and not exists (select 1 from step_runs s where s.bug_id = b.id \
                           and s.status = 'running') \
         order by b.updated_at",
    )
    .fetch_all(pool)
    .await?;
    for r in &waits {
        let sha: String = r.try_get("sha")?;
        out.push(Running {
            reference: r.try_get("reference")?,
            step: "waiting for CI".into(),
            run_id: None,
            elapsed_secs: secs(r.try_get("waited")?),
            cost_pu: None,
            typed_into: false,
            blocked: false,
            note: if sha.is_empty() {
                String::new()
            } else {
                format!("on {}", &sha[..sha.len().min(7)])
            },
        });
    }
    let queue = sqlx::query(
        "select pr_number, state, extract(epoch from now() - updated_at)::float8 as waited \
         from queue_entries where state in ('queued', 'updating', 'checking') \
         order by id",
    )
    .fetch_all(pool)
    .await?;
    for r in &queue {
        let state: String = r.try_get("state")?;
        out.push(Running {
            reference: "queue".into(),
            step: format!("PR #{}", r.try_get::<i32, _>("pr_number")?),
            run_id: None,
            elapsed_secs: secs(r.try_get("waited")?),
            cost_pu: None,
            typed_into: false,
            blocked: false,
            note: match state.as_str() {
                "checking" => "CI on main".into(),
                other => other.into(),
            },
        });
    }
    Ok(out)
}

/// Bugs that reached `done` today, newest first. Duration is from the
/// bug's creation to its last update (the merge).
async fn shipped_today(pool: &PgPool) -> anyhow::Result<Vec<Shipped>> {
    let rows = sqlx::query(
        "select r.name || '#' || b.issue_number as reference, b.title, \
                (extract(epoch from b.updated_at - b.created_at) / 60)::float8 as minutes, \
                coalesce(b.pr_number, 0) as pr, coalesce(b.merge_sha, '') as sha, \
                exists (select 1 from step_runs s where s.bug_id = b.id and s.typed_into) \
                    as typed_into \
         from bugs b join repos r on r.id = b.repo_id \
         where b.state = 'done' and b.updated_at >= date_trunc('day', now()) \
         order by b.updated_at desc, b.id desc",
    )
    .fetch_all(pool)
    .await?;
    rows.iter()
        .map(|r| {
            let sha: String = r.try_get("sha")?;
            Ok(Shipped {
                reference: r.try_get("reference")?,
                title: r.try_get("title")?,
                // One decimal, as the click dummy shows (3.5 min).
                minutes: (r.try_get::<f64, _>("minutes")? * 10.0).round() / 10.0,
                pr: r.try_get::<i32, _>("pr")?.max(0) as u64,
                commit: sha[..sha.len().min(7)].to_string(),
                typed_into: r.try_get("typed_into")?,
            })
        })
        .collect()
}

/// Plan usage of every step run of today's shipped bugs.
async fn shipped_cost(pool: &PgPool) -> anyhow::Result<f64> {
    Ok(sqlx::query_scalar(
        "select coalesce(sum(s.plan_usage), 0)::float8 from step_runs s \
         join bugs b on b.id = s.bug_id \
         where b.state = 'done' and b.updated_at >= date_trunc('day', now())",
    )
    .fetch_one(pool)
    .await?)
}

/// The daemon's heartbeat (U3): `alive` when it is under two passes old; the
/// detail is the time of the last pass, or `stale`.
async fn daemon(pool: &PgPool) -> anyhow::Result<DaemonStatus> {
    Ok(match b42_store::heartbeat::read(pool).await? {
        Some(h) if h.fresh() => DaemonStatus {
            alive: true,
            detail: h.at,
        },
        _ => DaemonStatus {
            alive: false,
            detail: "stale".into(),
        },
    })
}
