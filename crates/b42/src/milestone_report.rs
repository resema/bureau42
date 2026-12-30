//! `b42 milestone report <number>`: the G4 Demo bar (design section 4), measured from Postgres.
//!
//! Reads `milestones`, `features`, `accepts`, `step_runs`, `bugs`, `monitor`, `monitor_bugs`,
//! `inbox_items` and the `queue_entries` row of the seeded break; writes nothing. The numbers of
//! the bar are `ASSUMPTION`s of the design, not facts.
//!
//! Every item is PASS, FAIL or "not measured"; the bar is never called met while one is not
//! measured. What the schema cannot show:
//! - Nothing records that a feature was moved in the Plan tab, so "regroup" is checked by hand.
//! - The monitor's find is its `monitor_bugs` row; a bug is fixed when `bugs` has it `done`.
//! - The break is the `queue_entries` row that `b42 demo break` writes.
//!
//! Touches: SYS-43 counts up to `built`, which is G3's span. The G4 bar is about what comes after
//! (features "from `built` to `accepted`", the monitor, the reopening "with no touch"), so an item
//! of a feature counts from that feature's `built` on, and every item of a monitor or Accept bug
//! counts; earlier items are listed, not counted (Owner decision 2026-12-25).

use crate::demo::BREAK_BRANCH;
use anyhow::{Context, Result};
use b42_feature::names;
use sqlx::{PgPool, Row};
use std::fmt::Write;

/// The Demo bar of design section 4. ASSUMPTION: the design's numbers, not measured yet; the
/// Accept cost was raised from 0.15 by the owner (2026-12-25).
pub const BAR_FEATURES: usize = 2;
pub const BAR_ACCEPT_PU: f64 = 0.20;
pub const BAR_ACCEPT_MINUTES: f64 = 20.0;
pub const BAR_CLOSE_MINUTES: f64 = 2.0;
pub const BAR_MONITOR_MINUTES: f64 = 15.0;

#[derive(Debug, Clone)]
struct Feature {
    id: i64,
    repo_id: i64,
    issue: i32,
    title: String,
    state: String,
    built_s: Option<f64>,
    accepted_s: Option<f64>,
    accept_runs: i64,
    accept_pu: f64,
    /// Accept runs that are still running or reported no usage.
    accept_unknown: i64,
    /// The `accepts` row: its state and the red runs that opened bugs.
    accept_state: Option<String>,
    red_rounds: i32,
}

/// A bug of the milestone's features: of the monitor, or of the Accept step's red path.
#[derive(Debug, Clone)]
struct Bug {
    issue: i32,
    state: String,
}

/// A `monitor_bugs` row opened after the break, with its bug.
#[derive(Debug, Clone)]
struct Find {
    feature_id: i64,
    issue: i32,
    test: String,
    opened_s: f64,
    /// When the monitor saw the issue no longer open.
    closed_s: Option<f64>,
    /// `updated_at` of a `done` bug: when its fix was seen merged.
    fixed_s: Option<f64>,
}

#[derive(Debug, Clone)]
struct Touch {
    subject: String,
    kind: String,
    title: String,
    answered: bool,
    /// Raised for a monitor bug or one of its runs.
    on_bug: bool,
}

#[derive(Debug, Clone)]
struct Report {
    id: i64,
    name: String,
    state: String,
    now_s: f64,
    closed_s: Option<f64>,
    first_closed_s: Option<f64>,
    reopened_s: Option<f64>,
    features: Vec<Feature>,
    break_s: Option<f64>,
    bugs: Vec<Bug>,
    /// What the monitor found since the break.
    finds: Vec<Find>,
    /// The monitor has a row for a repository of the milestone.
    monitored: bool,
    touches: Vec<Touch>,
    /// Items of a feature from before it was `built`: G2's and G3's, not counted.
    before_built: Vec<Touch>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Fail,
    NotMeasured,
}

#[derive(Debug, Clone)]
struct BarItem {
    name: &'static str,
    verdict: Verdict,
    measured: String,
}

fn item(name: &'static str, verdict: Verdict, measured: impl Into<String>) -> BarItem {
    BarItem {
        name,
        verdict,
        measured: measured.into(),
    }
}

async fn load(pool: &PgPool, id: i64) -> Result<Report> {
    let m = sqlx::query(
        "select name, state, extract(epoch from now())::float8 as now_s,
                extract(epoch from closed_at)::float8 as closed_s,
                extract(epoch from first_closed_at)::float8 as first_closed_s,
                extract(epoch from reopened_at)::float8 as reopened_s
         from milestones where id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some(m) = m else {
        return crate::refuse(format!("no milestone {}", names::milestone(id)));
    };

    let rows = sqlx::query(
        "select f.id, f.repo_id, f.issue_number, f.title, f.state,
                extract(epoch from f.built_at)::float8 as built_s,
                extract(epoch from a.accepted_at)::float8 as accepted_s,
                count(s.id) as runs,
                coalesce(sum(s.plan_usage), 0)::float8 as pu,
                count(s.id) filter (where s.status = 'running' or s.plan_usage is null) as unknown,
                a.state as accept_state, coalesce(a.red_rounds, 0) as red_rounds
         from features f
         left join accepts a on a.feature_id = f.id
         left join step_runs s on s.feature_id = f.id and s.step = 'accept'
         where f.milestone_id = $1
         group by f.id, a.feature_id order by f.id",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    let mut features = vec![];
    for r in &rows {
        features.push(Feature {
            id: r.try_get("id")?,
            repo_id: r.try_get("repo_id")?,
            issue: r.try_get("issue_number")?,
            title: r.try_get("title")?,
            state: r.try_get("state")?,
            built_s: r.try_get("built_s")?,
            accepted_s: r.try_get("accepted_s")?,
            accept_runs: r.try_get("runs")?,
            accept_pu: r.try_get("pu")?,
            accept_unknown: r.try_get("unknown")?,
            accept_state: r.try_get("accept_state")?,
            red_rounds: r.try_get("red_rounds")?,
        });
    }
    let repos: Vec<i64> = features.iter().map(|f| f.repo_id).collect();

    let break_s: Option<f64> = sqlx::query_scalar(
        "select extract(epoch from max(updated_at))::float8 from queue_entries
         where repo_id = any($1) and branch = $2 and state = 'merged'",
    )
    .bind(&repos)
    .bind(BREAK_BRANCH)
    .fetch_one(pool)
    .await?;

    let ids: Vec<i64> = features.iter().map(|f| f.id).collect();
    // The monitor's and the Accept step's bugs, by the numbers they wrote down.
    let rows = sqlx::query(
        "select b.id, b.issue_number, b.state from bugs b
         where exists (select 1 from monitor_bugs m join features f on f.id = m.feature_id
                       where f.id = any($1) and f.repo_id = b.repo_id
                         and m.issue_number = b.issue_number)
            or exists (select 1 from accepts a join features f on f.id = a.feature_id
                       where f.id = any($1) and f.repo_id = b.repo_id
                         and b.issue_number = any(a.bug_issues))
         order by b.id",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    let mut bugs = vec![];
    let mut bug_ids: Vec<i64> = vec![];
    for r in &rows {
        bug_ids.push(r.try_get("id")?);
        bugs.push(Bug {
            issue: r.try_get("issue_number")?,
            state: r.try_get("state")?,
        });
    }

    let rows = sqlx::query(
        "select m.feature_id, m.issue_number, m.test,
                extract(epoch from m.opened_at)::float8 as opened_s,
                extract(epoch from m.closed_at)::float8 as closed_s,
                extract(epoch from b.updated_at)::float8 as fixed_s
         from monitor_bugs m
         join features f on f.id = m.feature_id
         left join bugs b on b.repo_id = f.repo_id and b.issue_number = m.issue_number
              and b.state = 'done'
         where f.id = any($1) and extract(epoch from m.opened_at)::float8 >= $2
         order by m.opened_at, m.issue_number",
    )
    .bind(&ids)
    .bind(break_s.unwrap_or(f64::MAX))
    .fetch_all(pool)
    .await?;
    let mut finds = vec![];
    for r in &rows {
        finds.push(Find {
            feature_id: r.try_get("feature_id")?,
            issue: r.try_get("issue_number")?,
            test: r.try_get("test")?,
            opened_s: r.try_get("opened_s")?,
            closed_s: r.try_get("closed_s")?,
            fixed_s: r.try_get("fixed_s")?,
        });
    }
    let monitored: bool =
        sqlx::query_scalar("select exists (select 1 from monitor where repo_id = any($1))")
            .bind(&repos)
            .fetch_one(pool)
            .await?;

    let runs: Vec<(i64, Option<i64>, Option<i64>)> = sqlx::query_as(
        "select id, feature_id, bug_id from step_runs
         where feature_id = any($1) or bug_id = any($2)",
    )
    .bind(&ids)
    .bind(&bug_ids)
    .fetch_all(pool)
    .await?;
    let first_built = features
        .iter()
        .filter_map(|f| f.built_s)
        .min_by(f64::total_cmp);

    let items = sqlx::query(
        "select subject, kind, title, repo_id, answer is not null as answered,
                extract(epoch from coalesce(answered_at, created_at))::float8 as at_s
         from inbox_items where answer is distinct from 'superseded' order by id",
    )
    .fetch_all(pool)
    .await?;
    let mut touches = vec![];
    let mut before_built = vec![];
    for r in &items {
        let subject: String = r.try_get("subject")?;
        let repo_id: Option<i64> = r.try_get("repo_id")?;
        let at: f64 = r.try_get("at_s")?;
        let run = subject
            .strip_prefix("run ")
            .and_then(|n| n.parse::<i64>().ok())
            .and_then(|n| runs.iter().find(|x| x.0 == n));
        let feature = features.iter().find(|f| {
            let s = format!("feature #{}", f.issue);
            subject == s
                || subject.starts_with(&format!("{s} "))
                || run.is_some_and(|x| x.1 == Some(f.id))
        });
        let on_bug = run.is_some_and(|x| x.2.is_some())
            || bugs.iter().any(|b| subject == format!("bug #{}", b.issue));
        let counted = if let Some(f) = feature {
            f.built_s.is_some_and(|b| at > b)
        } else {
            on_bug
                // A design PR's decision items name their repository, not a feature.
                || repo_id.is_some_and(|r| repos.contains(&r))
                    && first_built.is_some_and(|b| at > b)
        };
        let touch = Touch {
            subject,
            kind: r.try_get("kind")?,
            title: r.try_get("title")?,
            answered: r.try_get("answered")?,
            on_bug,
        };
        if counted {
            touches.push(touch);
        } else if feature.is_some() {
            before_built.push(touch);
        }
    }

    Ok(Report {
        id,
        name: m.try_get("name")?,
        state: m.try_get("state")?,
        now_s: m.try_get("now_s")?,
        closed_s: m.try_get("closed_s")?,
        first_closed_s: m.try_get("first_closed_s")?,
        reopened_s: m.try_get("reopened_s")?,
        features,
        break_s,
        bugs,
        finds,
        monitored,
        touches,
        before_built,
    })
}

fn mins(s: f64) -> String {
    format!("{:.1} min", s / 60.0)
}

/// Fail beats not measured beats pass; no feature is not measured.
fn worst(v: impl Iterator<Item = Verdict>) -> Verdict {
    let v: Vec<Verdict> = v.collect();
    if v.contains(&Verdict::Fail) {
        Verdict::Fail
    } else if v.is_empty() || v.contains(&Verdict::NotMeasured) {
        Verdict::NotMeasured
    } else {
        Verdict::Pass
    }
}

fn features_item(r: &Report) -> BarItem {
    let accepted = r
        .features
        .iter()
        .filter(|f| f.state == "accepted" && f.built_s.is_some())
        .count();
    let n = r.features.len();
    let verdict = if n != BAR_FEATURES {
        Verdict::Fail
    } else if accepted == n {
        Verdict::Pass
    } else {
        Verdict::NotMeasured
    };
    item(
        "two features from built to accepted",
        verdict,
        format!("{accepted} of {n} accepted"),
    )
}

fn touches_item(r: &Report) -> BarItem {
    let open = r.touches.iter().filter(|t| !t.answered).count();
    let done = !r.features.is_empty() && r.features.iter().all(|f| f.state == "accepted");
    let verdict = if !r.touches.is_empty() {
        Verdict::Fail
    } else if done {
        Verdict::Pass
    } else {
        Verdict::NotMeasured
    };
    item(
        "zero touches",
        verdict,
        format!(
            "{} answered, {open} open{}",
            r.touches.len() - open,
            if done {
                ""
            } else {
                "; not every feature is accepted"
            }
        ),
    )
}

fn accept_cost_item(r: &Report) -> BarItem {
    let each = r.features.iter().map(|f| {
        if f.accept_pu > BAR_ACCEPT_PU {
            (
                Verdict::Fail,
                format!("{} {:.3} pu", names::feature(f.issue), f.accept_pu),
            )
        } else if f.state != "accepted" || f.accept_runs == 0 || f.accept_unknown > 0 {
            (
                Verdict::NotMeasured,
                format!("{} not measured", names::feature(f.issue)),
            )
        } else {
            (
                Verdict::Pass,
                format!("{} {:.3} pu", names::feature(f.issue), f.accept_pu),
            )
        }
    });
    let (v, t): (Vec<_>, Vec<_>) = each.unzip();
    item(
        "Accept cost at most 0.20 pu per feature",
        worst(v.into_iter()),
        t.join(", "),
    )
}

fn accept_time_item(r: &Report) -> BarItem {
    let each = r.features.iter().map(|f| {
        let Some(built) = f.built_s else {
            return (
                Verdict::NotMeasured,
                format!("{} not built", names::feature(f.issue)),
            );
        };
        let spent = f.accepted_s.unwrap_or(r.now_s) - built;
        let late = spent / 60.0 > BAR_ACCEPT_MINUTES;
        match f.accepted_s {
            _ if late => (
                Verdict::Fail,
                format!("{} {}", names::feature(f.issue), mins(spent)),
            ),
            Some(_) => (
                Verdict::Pass,
                format!("{} {}", names::feature(f.issue), mins(spent)),
            ),
            None => (
                Verdict::NotMeasured,
                format!("{} not accepted", names::feature(f.issue)),
            ),
        }
    });
    let (v, t): (Vec<_>, Vec<_>) = each.unzip();
    item(
        "Accept takes at most 20 minutes per feature",
        worst(v.into_iter()),
        t.join(", "),
    )
}

fn close_item(r: &Report) -> BarItem {
    let name = "milestone closed within 2 minutes of the last accept";
    let last = r
        .features
        .iter()
        .map(|f| f.accepted_s.filter(|_| f.state == "accepted"))
        .collect::<Option<Vec<_>>>()
        .and_then(|v| v.into_iter().max_by(f64::total_cmp));
    let Some(last) = last else {
        return item(name, Verdict::NotMeasured, "not every feature is accepted");
    };
    if r.first_closed_s.is_none() && r.reopened_s.is_some() {
        return item(
            name,
            Verdict::NotMeasured,
            "the first close time is not stored",
        );
    }
    if r.first_closed_s.is_some_and(|c| c < last) {
        return item(
            name,
            Verdict::NotMeasured,
            "first closed before the last accept: its features changed since",
        );
    }
    let spent = r.first_closed_s.unwrap_or(r.now_s) - last;
    let late = spent / 60.0 > BAR_CLOSE_MINUTES;
    let (verdict, measured) = match r.first_closed_s {
        Some(_) if late => (Verdict::Fail, mins(spent)),
        Some(_) => (Verdict::Pass, mins(spent)),
        None if late => (Verdict::Fail, format!("still open after {}", mins(spent))),
        None => (Verdict::NotMeasured, "not closed yet".into()),
    };
    item(name, verdict, measured)
}

fn issues(finds: &[Find]) -> Vec<i32> {
    let mut v: Vec<i32> = finds.iter().map(|f| f.issue).collect();
    v.sort_unstable();
    v.dedup();
    v
}

fn monitor_item(r: &Report) -> BarItem {
    let name = "seeded break found within 15 minutes, one bug, no duplicate";
    let Some(broke) = r.break_s else {
        return item(name, Verdict::NotMeasured, "no seeded break recorded");
    };
    let Some(first) = r.finds.first() else {
        let since = r.now_s - broke;
        let (verdict, why) = if !r.monitored {
            (Verdict::NotMeasured, "; the monitor has no record")
        } else if since / 60.0 > BAR_MONITOR_MINUTES {
            (Verdict::Fail, "")
        } else {
            (Verdict::NotMeasured, "")
        };
        return item(
            name,
            verdict,
            format!("no bug {} after the break{why}", mins(since)),
        );
    };
    let found = first.opened_s - broke;
    let bugs = issues(&r.finds).len();
    // A duplicate is a second issue for the same test.
    let mut tests: Vec<(i64, &str, i32)> = r
        .finds
        .iter()
        .map(|f| (f.feature_id, f.test.as_str(), f.issue))
        .collect();
    tests.sort_unstable();
    tests.dedup();
    let rows = tests.len();
    tests.dedup_by_key(|t| (t.0, t.1));
    let duplicates = rows - tests.len();
    let pass = bugs == 1 && duplicates == 0 && found / 60.0 <= BAR_MONITOR_MINUTES;
    item(
        name,
        if pass { Verdict::Pass } else { Verdict::Fail },
        format!(
            "found after {}; {bugs} bug(s), {duplicates} duplicate(s)",
            mins(found)
        ),
    )
}

fn reopen_item(r: &Report) -> BarItem {
    let name = "milestone open while the bug is open, closed after the fix, no touch";
    let (Some(broke), false) = (r.break_s, r.finds.is_empty()) else {
        return item(
            name,
            Verdict::NotMeasured,
            "no monitor bug since a seeded break",
        );
    };
    let Some(reopened) = r.reopened_s.filter(|t| *t >= broke) else {
        return item(name, Verdict::Fail, "the milestone did not reopen");
    };
    if r.finds.iter().any(|f| f.closed_s.is_none()) {
        return match r.closed_s {
            Some(_) => item(name, Verdict::Fail, "closed while the bug is open"),
            None => item(name, Verdict::NotMeasured, "the bug is not fixed yet"),
        };
    }
    let Some(fixed) = r
        .finds
        .iter()
        .map(|f| f.fixed_s)
        .collect::<Option<Vec<_>>>()
        .map(|v| v.into_iter().fold(broke, f64::max))
    else {
        return item(
            name,
            Verdict::Fail,
            "the issue was closed without a fix by the bug lane",
        );
    };
    let Some(closed) = r.closed_s else {
        return item(name, Verdict::Fail, "still open after the fix");
    };
    let touched = r.touches.iter().any(|t| t.on_bug);
    // The milestone pass and the bug lane write in separate passes. ASSUMPTION: 30 s of slack.
    let early = closed + 30.0 < fixed;
    let verdict = if early || touched {
        Verdict::Fail
    } else {
        Verdict::Pass
    };
    let measured = format!(
        "{} bug(s) opened and fixed; reopened {} after the break, closed {} after the fix{}",
        issues(&r.finds).len(),
        mins(reopened - broke),
        mins(closed - fixed),
        if touched { ", with a touch" } else { "" }
    );
    item(name, verdict, measured)
}

fn bar(r: &Report) -> Vec<BarItem> {
    vec![
        features_item(r),
        touches_item(r),
        accept_cost_item(r),
        accept_time_item(r),
        close_item(r),
        monitor_item(r),
        reopen_item(r),
        item(
            "one feature moved in the Plan tab, no pull request",
            Verdict::NotMeasured,
            "Postgres keeps no history of moves; check by hand",
        ),
    ]
}

fn render(r: &Report) -> String {
    let mut o = String::new();
    let w = &mut o;
    let _ = writeln!(w, "milestone {} {}", names::milestone(r.id), r.name);
    let _ = writeln!(w, "state: {}", r.state);
    for f in &r.features {
        let accept = f.accept_state.as_deref().map_or_else(String::new, |s| {
            format!(" (accept: {s}, {} red round(s))", f.red_rounds)
        });
        let _ = writeln!(
            w,
            "  {} [{}] {}{accept}",
            names::feature(f.issue),
            f.state,
            f.title
        );
    }
    for b in &r.bugs {
        let _ = writeln!(w, "  bug #{} [{}]", b.issue, b.state);
    }
    for f in &r.finds {
        let _ = writeln!(w, "  monitor found: bug #{} {}", f.issue, f.test);
    }
    let _ = writeln!(
        w,
        "touches: {} (from each feature's built on; {} earlier item(s) not counted)",
        r.touches.len(),
        r.before_built.len()
    );
    for t in &r.touches {
        let _ = writeln!(w, "  - {} [{}] {}", t.subject, t.kind, t.title);
    }
    for t in &r.before_built {
        let _ = writeln!(w, "  - not counted: {} [{}] {}", t.subject, t.kind, t.title);
    }
    let _ = writeln!(w);
    let items = bar(r);
    for i in &items {
        let verdict = match i.verdict {
            Verdict::Pass => "PASS",
            Verdict::Fail => "FAIL",
            Verdict::NotMeasured => "not measured",
        };
        let _ = writeln!(w, "{verdict}  {}  ({})", i.name, i.measured);
    }
    let count = |v| items.iter().filter(|i| i.verdict == v).count();
    let (failed, unmeasured) = (count(Verdict::Fail), count(Verdict::NotMeasured));
    let _ = writeln!(w);
    let _ = if failed > 0 {
        writeln!(
            w,
            "Demo bar: NOT met ({failed} failed, {unmeasured} not measured). Do not read it as \
             met: propose changing the bar openly."
        )
    } else if unmeasured > 0 {
        writeln!(w, "Demo bar: not shown ({unmeasured} not measured).")
    } else {
        writeln!(w, "Demo bar: met.")
    };
    o
}

/// `b42 milestone report <number>`.
pub async fn run(pool: &PgPool, id: i64) -> Result<String> {
    let r = load(pool, id)
        .await
        .with_context(|| format!("report for milestone {}", names::milestone(id)))?;
    Ok(render(&r))
}
