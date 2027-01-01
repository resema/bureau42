//! Reads the two views from Postgres (SYS-28). The only writes here are the
//! selection and the window of the Plan tab ([`save_selected`],
//! [`save_window`]) and the board's pause and resume ([`pause_from_board`],
//! [`resume_from_board`]). The state-to-step mapping lives in [`crate::steps`].

use crate::cost::{self, Codex, CostInput, CostView, KindInput, RunInput};
use crate::dbpane::{self, DbInput, DbView, TableRow};
use crate::feature::{FeatureView, Handoff, StoryLine};
use crate::inbox::InboxItem;
use crate::model::{BoardView, DaemonStatus, Limits, NeedsYou, Running, Shipped};
use crate::plan::{self, Bug, Feature, MilestoneNode, PlanView, Story, Waiting};
use crate::prs::{self, PrInput, PrKind, PrsView};
use crate::steps::{self, BugRow, FeatureRow, StepsView};
use anyhow::Context;
use b42_feature::requirements::Requirement;
use b42_feature::roadmap::{Column, column};
use b42_feature::state::State;
use b42_store::first::{self, Wait};
use b42_store::{refs, shipped, usage};
use sqlx::{PgPool, Row};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

/// The panel's data, as of now.
pub async fn load_board(pool: &PgPool) -> anyhow::Result<BoardView> {
    Ok(BoardView {
        needs_you: needs_you(pool).await?,
        running: running(pool).await?,
        shipped_today: shipped_today(pool).await?,
        shipped_cost_pu: shipped::cost(pool).await?,
        daemon: daemon(pool).await?,
        first: first_line(pool).await?,
        paused: load_pause(pool).await?.map(Into::into),
        limits: Some(Limits {
            window: usage::plan_window(pool, usage::window_pu_from_env()?).await?,
            codex: codex(pool).await?,
        }),
    })
}

/// `first: demo#2, waits for …`: the chosen bug and what it waits for, without control
/// characters; `None` without a choice.
async fn first_line(pool: &PgPool) -> anyhow::Result<Option<String>> {
    let Some(chosen) = first::read(pool).await? else {
        return Ok(None);
    };
    let wait = first::waits_for(pool, usage::window_pu_from_env()?).await?;
    let wait = match wait {
        None => String::new(),
        Some(Wait::PlanWindow { frees_at: Some(at) }) => {
            format!(", waits for the plan window (frees {at})")
        }
        // Shorter than the words of first.rs, so a 40 column pane still shows why.
        Some(Wait::UsageUnreadable { why }) => format!(", pu cannot be read: {why}"),
        // These two name a thing; the words of every other wait are a clause of their own.
        Some(wait @ (Wait::Ci | Wait::OtherBug)) => format!(", waits for {wait}"),
        Some(wait) => format!(", {wait}"),
    };
    Ok(Some(plan::clean(&format!(
        "first: {}#{}{wait}",
        chosen.repo, chosen.issue
    ))))
}

/// The open inbox items with their bodies, in the Inbox order.
pub async fn load_inbox(pool: &PgPool) -> anyhow::Result<Vec<InboxItem>> {
    let rows = sqlx::query(&format!(
        "select i.id, i.kind, i.title, i.body, i.options, {reference} as reference, \
                extract(epoch from now() - i.created_at)::float8 as age \
         from inbox_items i where i.answer is null \
         order by case i.kind when 'intent' then 0 when 'cut' then 1 \
                  when 'exception' then 2 else 3 end, i.id",
        reference = refs::of_item("i")
    ))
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

/// The open pause, for the pane of `b42 inbox`; `None` when not paused.
pub async fn load_pause(pool: &PgPool) -> anyhow::Result<Option<b42_store::pause::Pause>> {
    b42_store::pause::current(pool).await
}

/// Pause as `b42 pause` does, recorded as made from the board by `who`.
pub async fn pause_from_board(pool: &PgPool, who: &str, note: Option<&str>) -> anyhow::Result<()> {
    b42_store::pause::pause(pool, who, "board", note).await?;
    Ok(())
}

/// Resume as `b42 resume` does, recorded as made from the board by `who`.
pub async fn resume_from_board(pool: &PgPool, who: &str) -> anyhow::Result<()> {
    b42_store::pause::resume(pool, who, "board").await?;
    Ok(())
}

/// The milestones, each with its features and their stories, as of now; the
/// features without a milestone come last as the group `no milestone`. A dropped feature is not
/// shown.
pub async fn load_plan(pool: &PgPool) -> anyhow::Result<PlanView> {
    let milestones = sqlx::query("select id, name, demo, state from milestones order by id")
        .fetch_all(pool)
        .await?;
    let features = sqlx::query(
        "select f.id, f.milestone_id, r.name || ' F' || f.issue_number as reference, \
                f.issue_number, f.title, f.state, f.body, f.next_rank, \
                f.started_at is not null as started, f.inbox_item_id, \
                (select i.answer is null from inbox_items i \
                 where i.id = f.inbox_item_id) as item_open, \
                (select left(to_char(max(a.accepted_at), 'Dy'), 2) \
                        || to_char(max(a.accepted_at), ' FMDD Mon') \
                 from accepts a where a.feature_id = f.id) as accepted_on \
         from features f join repos r on r.id = f.repo_id \
         where f.state <> 'dropped' order by f.issue_number, f.id",
    )
    .fetch_all(pool)
    .await?;
    let story_rows = sqlx::query(
        "select feature_id, story_id, coalesce(n, position + 1) as n, title, after, \
         cardinality(paths) as paths, state from stories order by feature_id, position",
    )
    .fetch_all(pool)
    .await?;
    let (mut fulfilled, requirements) = requirements(pool).await?;
    let mut nodes: Vec<MilestoneNode> = Vec::new();
    for g in &milestones {
        nodes.push(MilestoneNode {
            id: Some(g.try_get("id")?),
            name: g.try_get("name")?,
            demo: g.try_get("demo")?,
            state: g.try_get("state")?,
            features: Vec::new(),
        });
    }
    let mut no_milestone = MilestoneNode {
        id: None,
        name: "no milestone".into(),
        demo: String::new(),
        state: "open".into(),
        features: Vec::new(),
    };
    // Read once, and only when a card waits for a Check run.
    let mut held: Option<Option<String>> = None;
    // The place in `next` is one order over all rows and repositories.
    let mut ranked: Vec<(i64, i64)> = Vec::new();
    for f in &features {
        let state: String = f.try_get("state")?;
        let rank: Option<i64> = f.try_get("next_rank")?;
        let column = column(State::parse(&state)?, f.try_get("started")?, rank.is_some());
        if let (Some(Column::Next), Some(rank)) = (column, rank) {
            ranked.push((rank, f.try_get("id")?));
        }
    }
    ranked.sort_unstable();
    for f in &features {
        let id: i64 = f.try_get("id")?;
        let state: String = f.try_get("state")?;
        let ranked_at = ranked.iter().position(|r| r.1 == id);
        let rank: Option<i64> = f.try_get("next_rank")?;
        let Some(column) = column(State::parse(&state)?, f.try_get("started")?, rank.is_some())
        else {
            continue;
        };
        let body: String = f.try_get("body")?;
        let mut stories = Vec::new();
        for s in story_rows
            .iter()
            .filter(|s| s.get::<i64, _>("feature_id") == id)
        {
            stories.push(Story {
                id: s.try_get("story_id")?,
                n: s.try_get("n")?,
                title: s.try_get("title")?,
                after: s.try_get("after")?,
                paths: s.try_get::<i32, _>("paths")?.max(0) as usize,
                state: s.try_get("state")?,
            });
        }
        let waits = match (column, state.as_str()) {
            (Column::Now, "shaped" | "cut" | "exception") => {
                let item: Option<i64> = f.try_get("inbox_item_id")?;
                match (item, f.try_get::<Option<bool>, _>("item_open")?) {
                    (Some(item), Some(true)) => Some(Waiting::Owner(item)),
                    (Some(_), Some(false)) => Some(Waiting::Answered),
                    _ if state == "exception" => None,
                    _ => {
                        if held.is_none() {
                            held = Some(run_hold(pool).await?);
                        }
                        Some(check_wait(pool, id, held.clone().flatten()).await?)
                    }
                }
            }
            _ => None,
        };
        let feature = Feature {
            id,
            issue: f.try_get("issue_number")?,
            reference: f.try_get("reference")?,
            title: f.try_get("title")?,
            state,
            column,
            place: ranked_at.map(|i| i as i64 + 1),
            accepted_on: f.try_get("accepted_on")?,
            about: body
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or_default()
                .to_owned(),
            stories,
            requirements: fulfilled.remove(&id).unwrap_or_default(),
            waits,
        };
        let milestone: Option<i64> = f.try_get("milestone_id")?;
        match nodes
            .iter_mut()
            .find(|n| n.id == milestone && milestone.is_some())
        {
            Some(n) => n.features.push(feature),
            None => no_milestone.features.push(feature),
        }
    }
    if !no_milestone.features.is_empty() {
        nodes.push(no_milestone);
    }
    Ok(PlanView {
        milestones: nodes,
        requirements,
        bugs: open_bugs(pool).await?,
    })
}

/// What the Check step of a feature without an Inbox item is doing, from its latest run.
async fn check_wait(pool: &PgPool, feature: i64, held: Option<String>) -> anyhow::Result<Waiting> {
    let run: Option<(String, Option<String>)> = sqlx::query_as(
        "select status, exit_reason from step_runs \
         where feature_id = $1 and step = 'check' order by id desc limit 1",
    )
    .bind(feature)
    .fetch_optional(pool)
    .await?;
    let (status, reason) = run.unwrap_or_default();
    let running = status == "running";
    let failed = (status == "failed").then(|| match reason.as_deref() {
        Some("budget") => "over budget".to_owned(),
        Some("timeout") => "timed out".to_owned(),
        Some(other) => other.replace('-', " "),
        None => "no reason recorded".to_owned(),
    });
    Ok(Waiting::Check {
        running,
        failed,
        held: held.filter(|_| !running),
    })
}

/// Why a new Check run would not start now, as the run's own guard judges it; `None` when it
/// would, or when there is no reading recent enough to say.
async fn run_hold(pool: &PgPool) -> anyhow::Result<Option<String>> {
    let mut tx = pool.begin().await?;
    let guard = usage::guard(&mut tx, usage::window_pu_from_env()?, "check").await?;
    // Nothing is started: give the plan window lock back at once.
    tx.rollback().await?;
    let window = &guard.window;
    let frees = window
        .frees_at
        .as_ref()
        .map_or_else(String::new, |at| format!(" · frees {at}"));
    if window.usage_limit.is_some() {
        return Ok(Some(format!("usage limit hit{frees}")));
    }
    Ok(window.claude_pct.filter(|_| guard.held()).map(|used| {
        let expected = if guard.reserved > 0.0 {
            format!(" + {:.0} %", guard.reserved * 100.0)
        } else {
            String::new()
        };
        format!("plan window {used:.0} %{expected}{frees}")
    }))
}

/// The selected feature of `plan_view`, if one is stored.
pub async fn load_selected(pool: &PgPool) -> anyhow::Result<Option<i64>> {
    let row: Option<Option<i64>> = sqlx::query_scalar("select feature_id from plan_view")
        .fetch_optional(pool)
        .await?;
    Ok(row.flatten())
}

/// Store the selected feature in the one row of `plan_view`, instead of a bug.
pub async fn save_selected(pool: &PgPool, feature: i64) -> anyhow::Result<()> {
    sqlx::query(
        "insert into plan_view (id, feature_id) values (1, $1) \
         on conflict (id) do update set feature_id = excluded.feature_id, bug_id = null",
    )
    .bind(feature)
    .execute(pool)
    .await?;
    Ok(())
}

/// The selected bug of `plan_view`, if one is stored.
pub async fn load_selected_bug(pool: &PgPool) -> anyhow::Result<Option<i64>> {
    let row: Option<Option<i64>> = sqlx::query_scalar("select bug_id from plan_view")
        .fetch_optional(pool)
        .await?;
    Ok(row.flatten())
}

/// Store the selected bug in the one row of `plan_view`, instead of a feature.
pub async fn save_selected_bug(pool: &PgPool, bug: i64) -> anyhow::Result<()> {
    sqlx::query(
        "insert into plan_view (id, bug_id) values (1, $1) \
         on conflict (id) do update set bug_id = excluded.bug_id, feature_id = null",
    )
    .bind(bug)
    .execute(pool)
    .await?;
    Ok(())
}

/// Every bug that is neither done nor dropped, by number. Dropped is what
/// `Bug::dropped` of `b42-bug` says.
async fn open_bugs(pool: &PgPool) -> anyhow::Result<Vec<Bug>> {
    let rows = sqlx::query(
        "select b.id, b.issue_number, r.name || '#' || b.issue_number as reference, \
                b.title, b.state, \
                exists (select 1 from bug_first f where f.bug_id = b.id) as chosen \
         from bugs b join repos r on r.id = b.repo_id \
         where b.state <> 'done' \
           and not (b.state = 'exception' and coalesce(b.detail = 'dropped' \
                    or (b.resume_state is null and b.detail like 'dropped: %'), false)) \
         order by b.issue_number, b.id",
    )
    .fetch_all(pool)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(Bug {
                id: r.try_get("id")?,
                issue: r.try_get("issue_number")?,
                reference: r.try_get("reference")?,
                title: r.try_get("title")?,
                state: r.try_get("state")?,
                chosen: r.try_get("chosen")?,
            })
        })
        .collect()
}

/// The link in focus and the open window of `plan_view`.
pub async fn load_window(pool: &PgPool) -> anyhow::Result<(Option<String>, Option<String>)> {
    let row = sqlx::query_as("select link, open_window from plan_view")
        .fetch_optional(pool)
        .await?;
    Ok(row.unwrap_or_default())
}

/// Store the link in focus and the open window in the one row of `plan_view`.
pub async fn save_window(
    pool: &PgPool,
    link: Option<&str>,
    open: Option<&str>,
) -> anyhow::Result<()> {
    sqlx::query(
        "insert into plan_view (id, link, open_window) values (1, $1, $2) \
         on conflict (id) do update set link = excluded.link, open_window = excluded.open_window",
    )
    .bind(link)
    .bind(open)
    .execute(pool)
    .await?;
    Ok(())
}

/// What each feature fulfils (by its row id, StR then SYS, by number), and the copy of those
/// requirements and of every one linked from them.
async fn requirements(pool: &PgPool) -> anyhow::Result<(FulfilledIds, Requirements)> {
    let rows: Vec<(i64, i64, String, String)> = sqlx::query_as(
        "select l.feature_id, f.repo_id, r.name, l.requirement_id \
         from feature_requirements l join features f on f.id = l.feature_id \
         join repos r on r.id = f.repo_id where f.state <> 'dropped' \
         order by l.feature_id, split_part(l.requirement_id, '-', 1) <> 'StR', \
                  split_part(l.requirement_id, '-', 2)::bigint",
    )
    .fetch_all(pool)
    .await?;
    let mut fulfilled = FulfilledIds::new();
    let mut wanted = Vec::new();
    for (feature, repo_id, repo, id) in rows {
        fulfilled.entry(feature).or_default().push(id.clone());
        wanted.push((repo_id, repo, id));
    }
    let mut copy = Requirements::new();
    while let Some((repo_id, repo, id)) = wanted.pop() {
        let key = (repo, id);
        if copy.contains_key(&key) {
            continue;
        }
        if let Some(found) = b42_feature::requirements::read(pool, repo_id, &key.1).await? {
            wanted.extend(
                found
                    .links
                    .iter()
                    .map(|l| (repo_id, key.0.clone(), l.clone())),
            );
            copy.insert(key, found);
        }
    }
    Ok((fulfilled, copy))
}

type FulfilledIds = HashMap<i64, Vec<String>>;
type Requirements = BTreeMap<(String, String), Requirement>;

/// The feature with issue number `issue` (of `repo`, `owner/name` or its short name, when
/// several repositories hold one); its id.
pub async fn resolve_feature(pool: &PgPool, issue: i32, repo: Option<&str>) -> anyhow::Result<i64> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "select f.id from features f join repos r on r.id = f.repo_id \
         where f.issue_number = $1 and ($2::text is null or r.github = $2 or r.name = $2) \
         order by f.id",
    )
    .bind(issue)
    .bind(repo)
    .fetch_all(pool)
    .await?;
    match ids.as_slice() {
        [id] => Ok(*id),
        [] => anyhow::bail!("no feature with issue number {issue}"),
        _ => anyhow::bail!(
            "{} repositories have a feature {issue}; pass --repo",
            ids.len()
        ),
    }
}

/// One feature with its stories, as of now (G3 B4).
pub async fn load_feature(pool: &PgPool, id: i64) -> anyhow::Result<FeatureView> {
    let f = sqlx::query(
        "select r.name || ' F' || f.issue_number as reference, f.issue_number, f.title, f.state, \
         f.resume_state from features f join repos r on r.id = f.repo_id where f.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow::anyhow!("feature {id} is gone"))?;
    let state: String = f.try_get("state")?;
    let resume: Option<String> = f.try_get("resume_state")?;
    let step = b42_feature::state::State::parse(&state).ok().and_then(|s| {
        steps::feature_step(
            s,
            resume
                .as_deref()
                .and_then(|r| b42_feature::state::State::parse(r).ok()),
            false,
        )
    });
    let rows = sqlx::query(
        "select story_id, coalesce(n, position + 1) as n, title, after, paths, spec, state, \
         pr_number, detail \
         from stories where feature_id = $1 order by position",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    let runs = sqlx::query(
        "select story_id, step, id, \
                case when exit_reason = 'usage-limit' then exit_reason else status end as status \
         from step_runs \
         where feature_id = $1 and story_id is not null order by id",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    let stories = rows
        .iter()
        .map(|s| {
            let story: String = s.try_get("story_id")?;
            let mut handoffs = Vec::new();
            for r in runs
                .iter()
                .filter(|r| r.get::<String, _>("story_id") == story)
            {
                handoffs.push(Handoff {
                    step: r.try_get("step")?,
                    note: r.try_get("status")?,
                    run: r.try_get("id")?,
                });
            }
            Ok(StoryLine {
                id: story,
                n: s.try_get("n")?,
                title: s.try_get("title")?,
                after: s.try_get("after")?,
                paths: s.try_get("paths")?,
                spec: s.try_get("spec")?,
                state: s.try_get("state")?,
                pr: s.try_get("pr_number")?,
                detail: s.try_get("detail")?,
                never: vec![],
                handoffs,
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;
    Ok(FeatureView {
        reference: f.try_get("reference")?,
        issue: f.try_get("issue_number")?,
        title: f.try_get("title")?,
        state,
        step: step.map(str::to_owned),
        stories,
    })
}

/// SQL that tells whether a question whose `column` of `questions` is `id` is still open
/// (SYS-141). A question of a story or acceptance names its feature in `feature_id`.
fn open_question(column: &str, id: &str) -> String {
    format!(
        "exists (select 1 from questions k join inbox_items i on i.id = k.inbox_item_id \
         where k.{column} = {id} and i.answer is null)"
    )
}

/// Both lanes, as of now.
pub async fn load_steps(pool: &PgPool) -> anyhow::Result<StepsView> {
    let features = sqlx::query(&format!(
        "select r.name || ' F' || f.issue_number as reference, f.state, f.resume_state, \
                exists (select 1 from step_runs s where s.feature_id = f.id \
                        and s.step = 'shape' and s.status = 'running') as shape_running, \
                (exists (select 1 from inbox_items i where i.id = f.inbox_item_id \
                         and i.answer is null) or {question}) as needs_you \
         from features f join repos r on r.id = f.repo_id \
         order by f.issue_number",
        question = open_question("feature_id", "f.id")
    ))
    .fetch_all(pool)
    .await?;
    let bugs = sqlx::query(&format!(
        "select r.name || '#' || b.issue_number as reference, b.state, b.resume_state, \
                exists (select 1 from step_runs s where s.bug_id = b.id \
                        and s.step = 'fix' and s.status = 'running') as fix_running, \
                (exists (select 1 from inbox_items i where i.id = b.inbox_item_id \
                         and i.answer is null) or {question}) as needs_you \
         from bugs b join repos r on r.id = b.repo_id \
         where b.state <> 'done' or b.updated_at >= date_trunc('day', now()) \
         order by b.issue_number",
        question = open_question("bug_id", "b.id")
    ))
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
    for (kind, table, mark, running, extra, done) in [
        (
            PrKind::Feature,
            "features",
            "' F'",
            "s.feature_id = x.id",
            "false",
            "x.state not in ('planned', 'dropped')",
        ),
        (
            PrKind::Bug,
            "bugs",
            "'#'",
            "s.bug_id = x.id",
            "x.green_ci_url is not null",
            "x.state <> 'done'",
        ),
    ] {
        let rows = sqlx::query(&format!(
            "select r.name || {mark} || x.issue_number as reference, x.pr_number, x.state, \
                    x.resume_state, x.handoff, x.handoff_step, x.title, \
                    extract(epoch from now() - x.updated_at)::float8 as age, {extra} as green, \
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
                title: r.try_get("title")?,
                age_secs: secs(r.try_get("age")?),
            });
        }
    }
    Ok(prs::build(&inputs))
}

/// Open inbox items; the reference comes from the bug or feature that holds
/// the item, else from the item's own subject.
async fn needs_you(pool: &PgPool) -> anyhow::Result<Vec<NeedsYou>> {
    let rows = sqlx::query(&format!(
        "select i.id, i.kind, i.title, i.options, {reference} as reference, \
                extract(epoch from now() - i.created_at)::float8 as age, \
                case when di.inbox_item_id is not null \
                     then di.open_count || ' of ' || di.total_count || ' open' end as detail \
         from inbox_items i \
         left join decision_items di on di.inbox_item_id = i.id \
         where i.answer is null \
         order by case i.kind when 'intent' then 0 when 'cut' then 1 \
                  when 'exception' then 2 else 3 end, i.id",
        reference = refs::of_item("i")
    ))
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
    let runs = sqlx::query(&format!(
        "select s.id, s.step, {reference} as reference, \
                coalesce(f.title, '') as note, \
                extract(epoch from now() - s.started_at)::float8 as elapsed, \
                s.plan_usage::float8 as cost, s.typed_into, \
                exists (select 1 from inbox_items i where i.kind = 'permission' \
                        and i.answer is null and i.subject = 'run ' || s.id) as blocked \
         from step_runs s \
         left join features f on f.id = s.feature_id \
         where s.status = 'running' and s.story_id is null \
         order by s.started_at desc, s.id desc",
        reference = refs::of_run("s")
    ))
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
    // G3 B4 (SYS-42): a building feature is one line here; its story runs have their panes in
    // the feature's own workspace and are not listed one by one.
    let building = sqlx::query(
        "select r.name || ' F' || f.issue_number as reference, \
                (select count(*) from stories s where s.feature_id = f.id) as total, \
                (select count(*) from stories s where s.feature_id = f.id \
                    and s.state = 'shipped') as shipped, \
                (select count(*) from stories s where s.feature_id = f.id \
                    and s.state = 'satisfied') as satisfied, \
                (select count(*) from stories s where s.feature_id = f.id \
                    and s.state in ('testing', 'building')) as active, \
                extract(epoch from now() - coalesce((select min(s.started_at) from stories s \
                    where s.feature_id = f.id), f.updated_at))::float8 as elapsed, \
                (select sum(x.plan_usage)::float8 from step_runs x \
                    where x.feature_id = f.id and x.story_id is not null) as cost \
         from features f join repos r on r.id = f.repo_id \
         where f.state = 'building' order by f.issue_number",
    )
    .fetch_all(pool)
    .await?;
    for r in &building {
        out.push(Running {
            reference: r.try_get("reference")?,
            step: "building".into(),
            run_id: None,
            elapsed_secs: secs(r.try_get("elapsed")?),
            cost_pu: r.try_get("cost")?,
            note: format!(
                "{} of {} shipped{}, {} running",
                r.try_get::<i64, _>("shipped")?,
                r.try_get::<i64, _>("total")?,
                match r.try_get::<i64, _>("satisfied")? {
                    0 => String::new(),
                    n => format!(", {n} satisfied"),
                },
                r.try_get::<i64, _>("active")?
            ),
            typed_into: false,
            blocked: false,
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

/// Bugs that reached `done` and stories that shipped today, newest first.
/// Duration is from a bug's creation to its last update (the merge), and from
/// a story's `started_at` to its `shipped_at`.
async fn shipped_today(pool: &PgPool) -> anyhow::Result<Vec<Shipped>> {
    let rows = sqlx::query(&format!(
        "select r.name || '#' || b.issue_number as reference, b.title, \
                (extract(epoch from b.updated_at - b.created_at) / 60)::float8 as minutes, \
                coalesce(b.pr_number, 0) as pr, coalesce(b.merge_sha, '') as sha, \
                exists (select 1 from step_runs s where s.bug_id = b.id and s.typed_into) \
                    as typed_into, \
                b.updated_at as done_at \
         from bugs b join repos r on r.id = b.repo_id \
         where {bug} \
         union all \
         select r.name || ' F' || f.issue_number || '.' || coalesce(t.n, t.position + 1), \
                t.title, \
                (extract(epoch from t.shipped_at - coalesce(t.started_at, t.shipped_at)) \
                    / 60)::float8, \
                coalesce(t.pr_number, 0), coalesce(t.merge_sha, ''), \
                exists (select 1 from step_runs s where s.feature_id = t.feature_id \
                        and s.story_id = t.story_id and s.typed_into), \
                t.shipped_at \
         from stories t join features f on f.id = t.feature_id \
         join repos r on r.id = f.repo_id \
         where {story} \
         order by done_at desc, reference desc",
        bug = shipped::bug_today("b"),
        story = shipped::story_today("t"),
    ))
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

/// Postgres name of the host's time zone, for `$1`; UTC when Postgres does not know it.
const ZONE: &str = "coalesce((select name from pg_timezone_names where name = $1), 'UTC')";

/// Start of today in the host's time zone.
fn today_start() -> String {
    format!("(date_trunc('day', now() at time zone {ZONE}) at time zone {ZONE})")
}

fn month_start() -> String {
    format!("(date_trunc('month', now() at time zone {ZONE}) at time zone {ZONE})")
}

/// Today's pu and the pu of runs in flight.
async fn today_and_running(pool: &PgPool) -> anyhow::Result<(f64, f64)> {
    Ok(sqlx::query_as(&format!(
        "select coalesce(sum(plan_usage) filter (where started_at >= {today}), 0)::float8, \
                coalesce(sum(plan_usage) filter (where status = 'running'), 0)::float8 \
         from step_runs",
        today = today_start()
    ))
    .bind(b42_store::heartbeat::local_zone())
    .fetch_one(pool)
    .await?)
}

/// `ASSUMPTION`: the monthly Codex budget without its key (owner, 2026-12-27), as in
/// `b42_store::budget`.
const CODEX_MONTHLY_BUDGET_USD: f64 = 10.0;

/// The Codex spend of this month and of today against the budgets (#190). The spend is what
/// `b42_store::budget` counts: a run in flight is not spend yet. Change both together.
async fn codex(pool: &PgPool) -> anyhow::Result<Codex> {
    let plan = match b42_store::settings::logins()?.get("codex") {
        Some(b42_store::settings::Login::Plan { runs, hours }) => Some(
            usage::run_window(
                &mut *pool.acquire().await?,
                "codex",
                (runs.get(), hours.get()),
            )
            .await?,
        ),
        _ => None,
    };
    let (month_budget, day_budget_usd) = codex_budgets()?;
    let (month_usd, day_usd): (f64, f64) = sqlx::query_as(&format!(
        "select coalesce(sum(cost_usd) filter (where started_at >= {month}), 0)::float8, \
                coalesce(sum(cost_usd) filter (where started_at >= {today}), 0)::float8 \
         from step_runs \
         where agent = 'codex' and not counted_plan and not (status = 'running' \
               and started_at > now() - interval '{IN_FLIGHT_MINUTES} minutes')",
        month = month_start(),
        today = today_start(),
        IN_FLIGHT_MINUTES = usage::IN_FLIGHT_MINUTES,
    ))
    .bind(b42_store::heartbeat::local_zone())
    .fetch_one(pool)
    .await?;
    Ok(Codex {
        plan,
        month_usd,
        day_usd,
        month_budget_usd: month_budget.unwrap_or(CODEX_MONTHLY_BUDGET_USD),
        day_budget_usd,
    })
}

/// The monthly and the daily Codex budget of the settings file, read at each call.
///
/// `ASSUMPTION`: `b42_store` keeps its reader of these keys to itself, so the file is found by
/// the rule of `b42_store::settings::enable` and only the two keys are taken from it, after
/// `b42_store` checked the file.
fn codex_budgets() -> anyhow::Result<(Option<f64>, Option<f64>)> {
    b42_store::settings::usage_limit()?;
    let set = |v: &str| std::env::var_os(v).filter(|p| !p.is_empty());
    let Some(file) = set(b42_store::settings::FILE_ENV)
        .map(PathBuf::from)
        .or_else(|| set("HOME").map(|h| PathBuf::from(h).join(".config/bureau42/config.toml")))
    else {
        return Ok((None, None));
    };
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((None, None)),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", file.display())),
    };
    Ok((
        top_level_number(&text, "codex_monthly_budget_usd")?,
        top_level_number(&text, "codex_daily_budget_usd")?,
    ))
}

/// The number of `key` among the top-level keys of a TOML file, those before its first table.
fn top_level_number(text: &str, key: &str) -> anyhow::Result<Option<f64>> {
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            break;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if name.trim().trim_matches(['"', '\'']) != key {
            continue;
        }
        let value = value.split('#').next().unwrap_or_default();
        let value = value.trim().replace('_', "");
        let radix = [("0x", 16), ("0o", 8), ("0b", 2)]
            .iter()
            .find_map(|(prefix, radix)| value.strip_prefix(prefix).map(|d| (d, *radix)));
        let number = match radix {
            Some((digits, radix)) => i64::from_str_radix(digits, radix).ok().map(|n| n as f64),
            None => value.parse().ok(),
        };
        return number
            .map(Some)
            .with_context(|| format!("cannot read {key} from the settings file"));
    }
    Ok(None)
}

/// The one line of the runs tab (`b42 cost --line`).
pub async fn load_cost_line(pool: &PgPool) -> anyhow::Result<String> {
    let (today, running) = today_and_running(pool).await?;
    let window = usage::plan_window(pool, usage::window_pu_from_env()?).await?;
    let codex = codex(pool).await?;
    Ok(cost::line_with_codex(today, running, &window, Some(&codex)))
}

/// The cost pane's data, as of now. Read only.
pub async fn load_cost(pool: &PgPool) -> anyhow::Result<CostView> {
    let zone = b42_store::heartbeat::local_zone();
    let (today_pu, running_pu) = today_and_running(pool).await?;
    let (month_pu, all_pu, all_runs): (f64, f64, i64) = sqlx::query_as(&format!(
        "select coalesce(sum(plan_usage) filter (where started_at >= {month}), 0)::float8, \
                coalesce(sum(plan_usage), 0)::float8, count(*) \
         from step_runs",
        month = month_start()
    ))
    .bind(&zone)
    .fetch_one(pool)
    .await?;
    let all_features: i64 = sqlx::query_scalar("select count(*) from features")
        .fetch_one(pool)
        .await?;
    let (planned_pu, planned_features): (f64, i64) = sqlx::query_as(
        "select coalesce((select sum(s.plan_usage) from step_runs s \
                          join features f on f.id = s.feature_id where f.state = 'planned'), 0)::float8, \
                (select count(*) from features where state = 'planned')",
    )
    .fetch_one(pool)
    .await?;
    let window = usage::plan_window(pool, usage::window_pu_from_env()?).await?;

    let kinds = sqlx::query(&format!(
        "select step, count(*) as n, \
                coalesce(sum(coalesce(tokens_in, 0) + coalesce(tokens_out, 0) \
                             + coalesce(cache_read, 0) + coalesce(cache_write, 0)), 0)::bigint as tokens, \
                coalesce(sum(plan_usage), 0)::float8 as pu \
         from step_runs where started_at >= {today} group by step",
        today = today_start()
    ))
    .bind(&zone)
    .fetch_all(pool)
    .await?;
    let kinds = kinds
        .iter()
        .map(|r| {
            Ok::<_, sqlx::Error>(KindInput {
                step: r.try_get("step")?,
                count: r.try_get("n")?,
                tokens: r.try_get("tokens")?,
                pu: r.try_get("pu")?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    // The handoff of the owner counts only for the newest run of the step that wrote it.
    let runs = sqlx::query(&format!(
        "select s.id, to_char(s.started_at at time zone {ZONE}, 'HH24:MI') as started, s.step, \
                {reference} as reference, \
                coalesce(f.title, b.title, '') as title, \
                s.tokens_in, s.tokens_out, s.cache_read, s.cache_write, \
                case when not s.counted_plan then s.plan_usage::float8 end as plan_usage, s.wall_s::float8 as wall_s, \
                s.status, s.exit_reason, s.model, s.transcript_path is not null as has_transcript, \
                s.agent, s.counted_plan, s.cost_usd, s.cost_estimated, \
                case when s.id = (select max(x.id) from step_runs x where x.step = s.step \
                                  and x.feature_id is not distinct from s.feature_id \
                                  and x.bug_id is not distinct from s.bug_id) \
                     then coalesce(case when f.handoff_step = s.step then f.handoff end, \
                                   case when b.handoff_step = s.step then b.handoff end, '') \
                     else '' end as handoff \
         from step_runs s \
         left join bugs b on b.id = s.bug_id \
         left join features f on f.id = s.feature_id \
         order by s.started_at desc, s.id desc limit {RUN_ROWS}",
        reference = refs::of_run("s")
    ))
    .bind(&zone)
    .fetch_all(pool)
    .await?;
    let runs = runs
        .iter()
        .map(|r| {
            Ok::<_, sqlx::Error>(RunInput {
                id: r.try_get("id")?,
                started: r.try_get("started")?,
                step: r.try_get("step")?,
                reference: r.try_get("reference")?,
                title: if r.try_get("counted_plan")? {
                    format!("[plan] {}", r.try_get::<String, _>("title")?)
                } else {
                    r.try_get("title")?
                },
                tokens_in: r.try_get("tokens_in")?,
                tokens_out: r.try_get("tokens_out")?,
                cache_read: r.try_get("cache_read")?,
                cache_write: r.try_get("cache_write")?,
                plan_usage: r.try_get("plan_usage")?,
                wall_s: r.try_get("wall_s")?,
                status: r.try_get("status")?,
                exit_reason: r.try_get("exit_reason")?,
                model: r.try_get("model")?,
                has_transcript: r.try_get("has_transcript")?,
                handoff: r.try_get("handoff")?,
                cli: Some(r.try_get("agent")?),
                cost_usd: r.try_get("cost_usd")?,
                cost_estimated: r.try_get("cost_estimated")?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(cost::build(CostInput {
        today_pu,
        month_pu,
        all_pu,
        all_runs,
        all_features,
        planned_pu,
        planned_features,
        running_pu,
        window,
        codex: Some(codex(pool).await?),
        ci: None,
        extra_kinds: vec![],
        kinds,
        runs,
    }))
}

/// Step runs the containers list loads.
const RUN_ROWS: i64 = 50;

/// The DB pane's data, as of now. Read only.
pub async fn load_db(pool: &PgPool) -> anyhow::Result<DbView> {
    let zone = b42_store::heartbeat::local_zone();
    let (name, size_bytes): (String, i64) =
        sqlx::query_as("select current_database()::text, pg_database_size(current_database())")
            .fetch_one(pool)
            .await?;
    let migration: Option<(i64, String)> = sqlx::query_as(
        "select version, description from _sqlx_migrations where success \
         order by version desc limit 1",
    )
    .fetch_optional(pool)
    .await?;
    let heartbeat_age = b42_store::heartbeat::read(pool).await?.map(|h| h.age_secs);

    let running: Vec<(i64, f64)> = sqlx::query_as(
        "select id, extract(epoch from now() - started_at)::float8 from step_runs \
         where status = 'running' order by started_at, id",
    )
    .fetch_all(pool)
    .await?;
    let stuck: Vec<(String, String, f64)> = sqlx::query_as(&format!(
        "select r.name || ' F' || f.issue_number, f.state, \
                extract(epoch from now() - f.updated_at)::float8 \
         from features f join repos r on r.id = f.repo_id \
         where f.state <> all ($1) and f.updated_at < now() - interval '1 hour' \
               and not exists (select 1 from inbox_items i where i.id = f.inbox_item_id \
                               and i.answer is null) \
               and not {question} \
         order by f.updated_at",
        question = open_question("feature_id", "f.id")
    ))
    .bind(
        dbpane::FINAL_FEATURE_STATES
            .iter()
            .map(|s| (*s).to_owned())
            .collect::<Vec<_>>(),
    )
    .fetch_all(pool)
    .await?;
    let old_items: Vec<(i64, String, String, f64)> = sqlx::query_as(&format!(
        "select i.id, i.kind, {reference}, extract(epoch from now() - i.created_at)::float8 \
         from inbox_items i \
         where i.answer is null and i.created_at < now() - interval '24 hours' \
         order by i.created_at",
        reference = refs::of_item("i")
    ))
    .fetch_all(pool)
    .await?;
    let failed: Vec<(i32, String)> = sqlx::query_as(&format!(
        "select pr_number, detail from queue_entries \
         where state = 'failed' and updated_at >= {today} order by updated_at desc",
        today = today_start()
    ))
    .bind(&zone)
    .fetch_all(pool)
    .await?;
    let reruns: Vec<(String, String, i64)> = sqlx::query_as(&format!(
        "select coalesce(rb.name || '#' || b.issue_number, rf.name || ' F' || f.issue_number, '?'), \
                g.step, g.n \
         from (select bug_id, feature_id, step, count(*) as n from step_runs \
               where started_at >= {today} and step <> 'decide' \
               group by bug_id, feature_id, step \
               having count(*) > 1) g \
         left join bugs b on b.id = g.bug_id left join repos rb on rb.id = b.repo_id \
         left join features f on f.id = g.feature_id left join repos rf on rf.id = f.repo_id \
         order by g.n desc, 1, g.step",
        today = today_start()
    ))
    .bind(&zone)
    .fetch_all(pool)
    .await?;
    let id_blocks: Vec<(String, i64)> =
        sqlx::query_as("select kind, count(*) from feature_ids group by kind order by kind")
            .fetch_all(pool)
            .await?;

    let names: Vec<String> = sqlx::query_scalar(
        "select tablename::text from pg_tables \
         where schemaname = current_schema() and tablename <> '_sqlx_migrations' \
         order by tablename",
    )
    .fetch_all(pool)
    .await?;
    let mut tables = Vec::new();
    for name in names {
        let quoted = format!("\"{}\"", name.replace('"', "\"\""));
        let rows: i64 = sqlx::query_scalar(&format!("select count(*) from {quoted}"))
            .fetch_one(pool)
            .await?;
        let detail = table_detail(pool, &name, &quoted).await?;
        tables.push(TableRow { name, rows, detail });
    }
    let connections = b42_store::connections::read(&mut *pool.acquire().await?).await?;
    let opts = pool.connect_options();
    let host = format!("{}:{}", opts.get_host(), opts.get_port());
    Ok(dbpane::build(DbInput {
        name,
        host,
        migration,
        size_bytes,
        heartbeat_age,
        running,
        stuck,
        old_items,
        failed,
        reruns,
        id_blocks,
        tables,
        connections,
    }))
}

/// The short detail of a table: its rows grouped by the column that says most, `planned 4 ·
/// exception 1`. A table without such a column has none.
async fn table_detail(pool: &PgPool, name: &str, quoted: &str) -> anyhow::Result<String> {
    let group = match name {
        "features" | "bugs" | "queue_entries" | "stories" => "state",
        "step_runs" => "status",
        "feature_ids" => "kind",
        "feature_checks" => "verdict",
        "repos" => {
            let names: Vec<String> =
                sqlx::query_scalar("select name from repos order by name limit 4")
                    .fetch_all(pool)
                    .await?;
            return Ok(names.join(", "));
        }
        "inbox_items" => {
            let (open, answered): (i64, i64) = sqlx::query_as(
                "select count(*) filter (where answer is null), \
                        count(*) filter (where answer is not null) from inbox_items",
            )
            .fetch_one(pool)
            .await?;
            return Ok(if open + answered == 0 {
                String::new()
            } else {
                format!("open {open} · answered {answered}")
            });
        }
        _ => return Ok(String::new()),
    };
    let groups: Vec<(String, i64)> = sqlx::query_as(&format!(
        "select {group}::text, count(*) from {quoted} group by 1 order by 2 desc, 1 limit 6"
    ))
    .fetch_all(pool)
    .await?;
    Ok(groups
        .iter()
        .map(|(g, n)| format!("{g} {n}"))
        .collect::<Vec<_>>()
        .join(" · "))
}
