//! `b42 feature report <issue>`: the G3 Demo bar (design Q7 A), measured from Postgres.
//!
//! Reads `features`, `stories`, `step_runs`, `inbox_items` and the design PR's `queue_entries`
//! row; writes nothing. The numbers of the bar are `ASSUMPTION`s of the design, not facts.
//!
//! What the schema cannot show (said in the output, not hidden):
//! - There is no timestamp for "planned". The design PR's queue entry (`merged`) stands for it;
//!   without one the report falls back to the first story start and says so.
//! - Stories keep no state history. "At once" is measured from the step runs of the stories
//!   (Test, Build, Rebase/Resolve): two runs of different stories overlapping in time. The span
//!   from `stories.started_at` to `stories.shipped_at` (which also holds the wait for CI and the
//!   queue) is shown as an upper bound.

use anyhow::{Context, Result};
use b42_feature::names;
use sqlx::{PgPool, Row};
use std::fmt::Write;

/// The Demo bar of design Q7 A. ASSUMPTION: the numbers are the design's, not measured yet.
pub const BAR_STORIES: usize = 3;
pub const BAR_AT_ONCE: usize = 2;
pub const BAR_MINUTES: f64 = 45.0;
pub const BAR_PU: f64 = 1.0;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct RunStat {
    pub runs: usize,
    pub failed: usize,
    pub pu: f64,
    pub wall_s: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoryReport {
    pub story_id: String,
    /// Its number in the plan: `F54.2`.
    pub n: i32,
    pub state: String,
    pub test: RunStat,
    pub build: RunStat,
    /// Rebase and Resolve runs of the story.
    pub rebase: RunStat,
    /// Inbox exceptions raised for the story.
    pub exceptions: usize,
    /// `started_at` to `shipped_at` (or now), seconds; includes CI and queue waits.
    pub in_flight_s: Option<f64>,
}

impl StoryReport {
    pub fn pu(&self) -> f64 {
        self.test.pu + self.build.pu + self.rebase.pu
    }
    pub fn wall_s(&self) -> f64 {
        self.test.wall_s + self.build.wall_s + self.rebase.wall_s
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Touch {
    pub subject: String,
    pub kind: String,
    pub title: String,
    pub answered: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub issue: i32,
    /// The repository's short name.
    pub repo: String,
    pub title: String,
    pub state: String,
    /// UTC text of the moment taken as `planned`, and where it came from.
    pub planned_at: Option<String>,
    pub planned_source: &'static str,
    pub built_at: Option<String>,
    /// Seconds from `planned` to `built` (to now while not built).
    pub wall_s: Option<f64>,
    pub stories: Vec<StoryReport>,
    /// Plan usage of every run from `planned` to `built` (story runs and feature runs).
    pub total_pu: f64,
    /// Runs started after `built` (Accept and later), by step; not part of the bar.
    pub after_built: Vec<(String, RunStat)>,
    pub running_runs: usize,
    pub max_runs_at_once: usize,
    pub max_in_flight: usize,
    /// Answered Inbox items from `planned` to `built`, for the feature, its stories and their
    /// runs.
    pub touches: Vec<Touch>,
    /// Items still open for the feature (each would stop the run), raised until `built`.
    pub open_items: usize,
    /// Items answered after `built`, and open ones raised after it; not part of the bar.
    pub after_built_touches: Vec<Touch>,
}

/// Highest number of intervals `(start, end)` that overlap at one instant; intervals of the
/// same group (story) count once. Touching ends do not overlap.
pub fn max_overlap(intervals: &[(f64, f64, usize)]) -> usize {
    // (time, +1/-1, group): ends sort before starts at the same time.
    let mut ev: Vec<(f64, i32, usize)> = vec![];
    for &(s, e, g) in intervals {
        ev.push((s, 1, g));
        ev.push((e.max(s), -1, g));
    }
    ev.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut open: std::collections::HashMap<usize, i32> = Default::default();
    let mut best = 0;
    for (_, d, g) in ev {
        *open.entry(g).or_default() += d;
        best = best.max(open.values().filter(|n| **n > 0).count());
    }
    best
}

pub async fn load(pool: &PgPool, repo: Option<&str>, issue: i32) -> Result<Report> {
    let rows = sqlx::query(
        "select f.id, r.name as repo, f.title, f.state, f.queue_entry_id,
                extract(epoch from now())::float8 as now_s,
                extract(epoch from f.updated_at)::float8 as updated_s,
                to_char(f.updated_at at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS') as updated_txt,
                extract(epoch from f.built_at)::float8 as built_s,
                to_char(f.built_at at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS') as built_txt
         from features f join repos r on r.id = f.repo_id
         where f.issue_number = $1 and ($2::text is null or r.github = $2)",
    )
    .bind(issue)
    .bind(repo)
    .fetch_all(pool)
    .await?;
    let f = match rows.as_slice() {
        [one] => one,
        [] => return crate::refuse(format!("no feature with issue number {issue}")),
        _ => return crate::refuse("several repositories have that issue number; pass --repo"),
    };
    let fid: i64 = f.try_get("id")?;
    let state: String = f.try_get("state")?;
    let now_s: f64 = f.try_get("now_s")?;
    let queue_entry: Option<i64> = f.try_get("queue_entry_id")?;

    // planned: the merge of the design PR; else the first story start.
    let mut planned: Option<(f64, String)> = None;
    let mut planned_source = "none";
    if let Some(q) = queue_entry {
        let r = sqlx::query(
            "select extract(epoch from updated_at)::float8 as s,
                    to_char(updated_at at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS') as t
             from queue_entries where id = $1 and state = 'merged'",
        )
        .bind(q)
        .fetch_optional(pool)
        .await?;
        if let Some(r) = r {
            planned = Some((r.try_get("s")?, r.try_get("t")?));
            planned_source = "design PR merged (queue entry)";
        }
    }
    if planned.is_none() {
        let r = sqlx::query(
            "select extract(epoch from min(started_at))::float8 as s,
                    to_char(min(started_at) at time zone 'utc', 'YYYY-MM-DD HH24:MI:SS') as t
             from stories where feature_id = $1",
        )
        .bind(fid)
        .fetch_one(pool)
        .await?;
        if let Some(s) = r.try_get::<Option<f64>, _>("s")? {
            planned = Some((s, r.try_get("t")?));
            planned_source = "first story start (approximation)";
        }
    }
    let planned_s = planned.as_ref().map_or(f64::NEG_INFINITY, |p| p.0);

    // `built_at` stays when Accept moves the feature on; a `built` one without it was last
    // saved when it got there.
    let built_s: Option<f64> = f.try_get("built_s")?;
    let (built_at, end_s) = match built_s {
        Some(s) => (Some(f.try_get::<String, _>("built_txt")?), s),
        None if state == "built" => (
            Some(f.try_get::<String, _>("updated_txt")?),
            f.try_get::<f64, _>("updated_s")?,
        ),
        None => (None, now_s),
    };
    let wall_s = planned.as_ref().map(|p| (end_s - p.0).max(0.0));
    // Touches count up to `built`; all of them while not built.
    let touch_end_s = if built_at.is_some() {
        end_s
    } else {
        f64::INFINITY
    };

    // Runs of the feature from `planned` on.
    let runs = sqlx::query(
        "select id, story_id, step, status,
                coalesce(plan_usage, 0)::float8 as pu,
                coalesce(wall_s, extract(epoch from (coalesce(ended_at, now()) - started_at)))::float8 as wall,
                extract(epoch from started_at)::float8 as s,
                extract(epoch from coalesce(ended_at, now()))::float8 as e,
                coalesce(started_at > (select built_at from features where id = $1), false)
                    as after_built
         from (select id, story_id, step, plan_usage, wall_s, started_at, ended_at, feature_id,
                      -- #159, #403: a run stopped by a usage or rate limit is no failure.
                      case when exit_reason in ('usage-limit', 'rate-limit') then exit_reason
                          else status end as status
               from step_runs) runs
         where feature_id = $1
           and (story_id is not null or extract(epoch from started_at) >= $2)
         order by id",
    )
    .bind(fid)
    .bind(planned_s.max(-1e18))
    .fetch_all(pool)
    .await?;

    let story_rows = sqlx::query(
        "select story_id, coalesce(n, position + 1) as n, state,
                extract(epoch from started_at)::float8 as s,
                extract(epoch from coalesce(shipped_at, now()))::float8 as e
         from stories where feature_id = $1 order by position",
    )
    .bind(fid)
    .fetch_all(pool)
    .await?;

    let mut stories: Vec<StoryReport> = vec![];
    let mut in_flight: Vec<(f64, f64, usize)> = vec![];
    for (i, r) in story_rows.iter().enumerate() {
        let s: Option<f64> = r.try_get("s")?;
        let e: f64 = r.try_get("e")?;
        if let Some(s) = s {
            in_flight.push((s, e, i));
        }
        stories.push(StoryReport {
            story_id: r.try_get("story_id")?,
            n: r.try_get("n")?,
            state: r.try_get("state")?,
            test: RunStat::default(),
            build: RunStat::default(),
            rebase: RunStat::default(),
            exceptions: 0,
            in_flight_s: s.map(|s| (e - s).max(0.0)),
        });
    }

    let mut total_pu = 0.0;
    let mut after_built: Vec<(String, RunStat)> = vec![];
    let mut running_runs = 0;
    let mut spans: Vec<(f64, f64, usize)> = vec![];
    let mut run_ids: Vec<i64> = vec![];
    for r in &runs {
        let id: i64 = r.try_get("id")?;
        run_ids.push(id);
        let story_id: Option<String> = r.try_get("story_id")?;
        let step: String = r.try_get("step")?;
        let status: String = r.try_get("status")?;
        let pu: f64 = r.try_get("pu")?;
        let wall: f64 = r.try_get("wall")?;
        if r.try_get("after_built")? {
            let i = match after_built.iter().position(|(s, _)| *s == step) {
                Some(i) => i,
                None => {
                    after_built.push((step, RunStat::default()));
                    after_built.len() - 1
                }
            };
            let stat = &mut after_built[i].1;
            stat.runs += 1;
            stat.failed += usize::from(status == "failed");
            stat.pu += pu;
            stat.wall_s += wall;
            continue;
        }
        total_pu += pu;
        if status == "running" {
            running_runs += 1;
        }
        let Some(idx) = story_id
            .as_ref()
            .and_then(|sid| stories.iter().position(|s| &s.story_id == sid))
        else {
            continue;
        };
        let stat = match step.as_str() {
            "test" => &mut stories[idx].test,
            "build" => &mut stories[idx].build,
            "rebase" | "resolve" => &mut stories[idx].rebase,
            _ => continue,
        };
        stat.runs += 1;
        stat.failed += usize::from(status == "failed");
        stat.pu += pu;
        stat.wall_s += wall;
        spans.push((r.try_get("s")?, r.try_get("e")?, idx));
    }

    // Inbox items: the feature, its stories, and the permission prompts of its runs.
    let items = sqlx::query(
        "select subject, kind, title, answer is not null as answered,
                extract(epoch from answered_at)::float8 as answered_s,
                extract(epoch from created_at)::float8 as created_s
         from inbox_items
         where subject = $1 or subject like $2 or subject = any ($3)
         order by id",
    )
    .bind(format!("feature #{issue}"))
    .bind(format!("feature #{issue} story %"))
    .bind(
        run_ids
            .iter()
            .map(|i| format!("run {i}"))
            .collect::<Vec<_>>(),
    )
    .fetch_all(pool)
    .await?;
    let mut touches = vec![];
    let mut open_items = 0;
    let mut after_built_touches = vec![];
    for r in &items {
        let subject: String = r.try_get("subject")?;
        let kind: String = r.try_get("kind")?;
        let answered: bool = r.try_get("answered")?;
        if kind == "exception"
            && let Some(sl) = stories
                .iter_mut()
                .find(|s| subject == format!("feature #{issue} story {}", s.story_id))
        {
            sl.exceptions += 1;
        }
        let at: f64 = if answered {
            r.try_get::<Option<f64>, _>("answered_s")?.unwrap_or(0.0)
        } else {
            r.try_get("created_s")?
        };
        let touch = Touch {
            subject,
            kind,
            title: r.try_get("title")?,
            answered,
        };
        if at > touch_end_s {
            after_built_touches.push(touch);
        } else if !answered {
            open_items += 1;
        } else if at >= planned_s {
            // Items answered before `planned` belong to G2's touches (T1, T2), not to the bar.
            touches.push(touch);
        }
    }

    Ok(Report {
        issue,
        repo: f.try_get("repo")?,
        title: f.try_get("title")?,
        state,
        planned_at: planned.map(|p| p.1),
        planned_source,
        built_at,
        wall_s,
        stories,
        total_pu,
        after_built,
        running_runs,
        max_runs_at_once: max_overlap(&spans),
        max_in_flight: max_overlap(&in_flight),
        touches,
        open_items,
        after_built_touches,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarItem {
    pub name: String,
    pub pass: bool,
    pub measured: String,
}

/// Pass or fail for every item of the bar. A fail is never read as met: the bar is changed
/// openly (a proposal to the owner), see `docs/design/G3-results.md`.
pub fn bar(r: &Report) -> Vec<BarItem> {
    let shipped = r.stories.iter().filter(|s| s.state == "shipped").count();
    let item = |name: &str, pass: bool, measured: String| BarItem {
        name: name.into(),
        pass,
        measured,
    };
    let minutes = r.wall_s.map(|s| s / 60.0);
    let built = r.built_at.is_some();
    vec![
        item(
            "three stories shipped",
            r.stories.len() == BAR_STORIES && shipped == BAR_STORIES,
            format!("{shipped} of {} shipped", r.stories.len()),
        ),
        item("feature reached built", built, format!("state {}", r.state)),
        item(
            "at least two stories at once",
            r.max_runs_at_once >= BAR_AT_ONCE,
            format!("{} story(s) with a run at once", r.max_runs_at_once),
        ),
        item(
            "zero touches",
            r.touches.is_empty() && r.open_items == 0,
            format!("{} answered, {} open", r.touches.len(), r.open_items),
        ),
        item(
            "at most 45 minutes planned to built",
            built && minutes.is_some_and(|m| m <= BAR_MINUTES),
            minutes.map_or("no planned time".into(), |m| format!("{m:.1} min")),
        ),
        item(
            "at most 1.0 pu planned to built",
            built && r.total_pu <= BAR_PU,
            format!("{:.3} pu", r.total_pu),
        ),
    ]
}

fn mins(s: f64) -> String {
    format!("{:.1} min", s / 60.0)
}

pub fn render(r: &Report) -> String {
    let mut o = String::new();
    let w = &mut o;
    let _ = writeln!(w, "{} {} {}", r.repo, names::feature(r.issue), r.title);
    let _ = writeln!(w, "state: {}", r.state);
    let _ = writeln!(
        w,
        "planned: {} (source: {})",
        r.planned_at.as_deref().unwrap_or("unknown"),
        r.planned_source
    );
    let _ = writeln!(w, "built:   {}", r.built_at.as_deref().unwrap_or("not yet"));
    let _ = writeln!(
        w,
        "planned to built: {}   plan usage: {:.3} pu{}",
        r.wall_s.map_or("unknown".into(), mins),
        r.total_pu,
        if r.running_runs > 0 {
            format!("   ({} run(s) still running)", r.running_runs)
        } else {
            String::new()
        }
    );
    if !r.after_built.is_empty() {
        let steps: Vec<String> = r
            .after_built
            .iter()
            .map(|(step, x)| format!("{step} {}x {:.3} pu", x.runs, x.pu))
            .collect();
        let _ = writeln!(w, "after built: {}", steps.join(", "));
    }
    if !r.after_built_touches.is_empty() {
        let answered = r.after_built_touches.iter().filter(|t| t.answered).count();
        let _ = writeln!(
            w,
            "after built: {answered} answered, {} open Inbox item(s), not counted as touches",
            r.after_built_touches.len() - answered
        );
        for t in &r.after_built_touches {
            let _ = writeln!(w, "  - {} [{}] {}", t.subject, t.kind, t.title);
        }
    }
    let _ = writeln!(w);
    let name = |s: &StoryReport| names::story(r.issue, s.n, &s.story_id);
    let col = r
        .stories
        .iter()
        .map(|s| name(s).chars().count())
        .max()
        .unwrap_or(0)
        .max(14);
    let _ = writeln!(
        w,
        "{:<col$} {:<10} {:>14} {:>14} {:>14} {:>9} {:>9} {:>5} {:>10}",
        "story", "state", "test", "build", "rebase/resolve", "pu", "wall", "exc", "in flight"
    );
    for s in &r.stories {
        let cell = |x: &RunStat| format!("{}x {:.3}pu", x.runs, x.pu);
        let _ = writeln!(
            w,
            "{:<col$} {:<10} {:>14} {:>14} {:>14} {:>9.3} {:>9} {:>5} {:>10}",
            name(s),
            s.state,
            cell(&s.test),
            cell(&s.build),
            cell(&s.rebase),
            s.pu(),
            mins(s.wall_s()),
            s.exceptions,
            s.in_flight_s.map_or("-".into(), mins)
        );
    }
    let _ = writeln!(w);
    let _ = writeln!(
        w,
        "at once: {} stories with a run at once; {} stories in flight at most \
         (started to shipped, includes CI and queue waits)",
        r.max_runs_at_once, r.max_in_flight
    );
    let _ = writeln!(
        w,
        "touches: {} answered {}",
        r.touches.len(),
        if r.built_at.is_some() {
            "from planned to built"
        } else {
            "since planned"
        }
    );
    for t in &r.touches {
        let _ = writeln!(w, "  - {} [{}] {}", t.subject, t.kind, t.title);
    }
    if r.open_items > 0 {
        let _ = writeln!(w, "  open items: {}", r.open_items);
    }
    let _ = writeln!(w);
    let items = bar(r);
    for i in &items {
        let _ = writeln!(
            w,
            "{}  {}  ({})",
            if i.pass { "PASS" } else { "FAIL" },
            i.name,
            i.measured
        );
    }
    if items.iter().all(|i| i.pass) {
        let _ = writeln!(w, "\nDemo bar: met.");
    } else {
        let _ = writeln!(
            w,
            "\nDemo bar: NOT met. Do not read it as met: propose changing the bar openly."
        );
    }
    o
}

/// `b42 feature report <issue>`.
pub async fn run(pool: &PgPool, repo: Option<&str>, issue: i32) -> Result<String> {
    let r = load(pool, repo, issue)
        .await
        .with_context(|| format!("report for feature {}", names::feature(issue)))?;
    Ok(render(&r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_once_counts_stories_not_runs() {
        // A: 0-10, B: 5-15, C: 20-30; A has two runs that overlap each other.
        let v = [
            (0.0, 10.0, 0),
            (2.0, 4.0, 0),
            (5.0, 15.0, 1),
            (20.0, 30.0, 2),
        ];
        assert_eq!(max_overlap(&v), 2);
    }

    #[test]
    fn touching_ends_do_not_overlap() {
        assert_eq!(max_overlap(&[(0.0, 5.0, 0), (5.0, 9.0, 1)]), 1);
        assert_eq!(max_overlap(&[]), 0);
    }
}
