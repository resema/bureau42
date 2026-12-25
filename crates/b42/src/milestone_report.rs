//! `b42 milestone report <number>`: the G4 Demo bar (design section 4), measured from Postgres.
//!
//! Reads `milestones`, `features`, `accepts`, `step_runs`, `bugs`, `inbox_items` and the
//! `queue_entries` row of the seeded break; writes nothing. A bug the Accept step opened for a red
//! scenario (`accepts.bug_issues`) counts for touches, not as the monitor's find. The numbers of the bar are
//! `ASSUMPTION`s of the design, not facts.
//!
//! Every item is PASS, FAIL or "not measured"; the bar is never called met while one is not
//! measured. What the schema cannot show:
//! - A reopening clears `milestones.closed_at`, so after one the first close cannot be timed.
//! - Nothing records that a feature was moved in the Plan tab, so "regroup" is checked by hand.
//! - A monitor bug is told by the hidden marker `<!-- b42:acceptance feature=<issue> ...` in its
//!   body; its time is when bureau42 recorded it, not when the issue was opened.
//! - The break is the `queue_entries` row that `b42 demo break` writes.
//!
//! Touches: SYS-43 counts up to `built`, which is G3's span. The G4 bar is about what comes after
//! (features "from `built` to `accepted`", the monitor, the reopening "with no touch"), so an item
//! of a feature counts from that feature's `built` on, and every item of a monitor bug counts.
//! ASSUMPTION: that span.

use crate::demo::BREAK_BRANCH;
use anyhow::{Context, Result};
use sqlx::{PgPool, Row};
use std::fmt::Write;

/// The Demo bar of design section 4. ASSUMPTION: the design's numbers, not measured yet.
pub const BAR_FEATURES: usize = 2;
pub const BAR_ACCEPT_PU: f64 = 0.15;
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
    /// The `accepts` row: its state, the red runs that opened bugs and the last round's bugs.
    accept_state: Option<String>,
    red_rounds: i32,
    bug_issues: Vec<i32>,
}

#[derive(Debug, Clone)]
struct Bug {
    issue: i32,
    state: String,
    created_s: f64,
    updated_s: f64,
    /// The marker line, for the duplicate check.
    marker: String,
    /// Opened or taken over by the Accept step (`accepts.bug_issues`), so not the monitor's.
    from_accept: bool,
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
    reopened_s: Option<f64>,
    features: Vec<Feature>,
    break_s: Option<f64>,
    /// Monitor and Accept bugs of the milestone's features.
    bugs: Vec<Bug>,
    touches: Vec<Touch>,
    /// Items of a feature from before it was `built`: G2's and G3's, not counted.
    before_built: usize,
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

/// The marker's start for feature issue `n`; the space keeps `1` from matching `12`.
fn marker(n: i32) -> String {
    format!("<!-- b42:acceptance feature={n} ")
}

async fn load(pool: &PgPool, id: i64) -> Result<Report> {
    let m = sqlx::query(
        "select name, state, extract(epoch from now())::float8 as now_s,
                extract(epoch from closed_at)::float8 as closed_s,
                extract(epoch from reopened_at)::float8 as reopened_s
         from milestones where id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some(m) = m else {
        return crate::refuse(format!("no milestone {id}"));
    };

    let rows = sqlx::query(
        "select f.id, f.repo_id, f.issue_number, f.title, f.state,
                extract(epoch from f.built_at)::float8 as built_s,
                extract(epoch from a.accepted_at)::float8 as accepted_s,
                count(s.id) as runs,
                coalesce(sum(s.plan_usage), 0)::float8 as pu,
                count(s.id) filter (where s.status = 'running' or s.plan_usage is null) as unknown,
                a.state as accept_state, coalesce(a.red_rounds, 0) as red_rounds,
                coalesce(a.bug_issues, '{}') as bug_issues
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
            bug_issues: r.try_get("bug_issues")?,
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

    let rows = sqlx::query(
        "select id, repo_id, issue_number, state, body,
                extract(epoch from created_at)::float8 as created_s,
                extract(epoch from updated_at)::float8 as updated_s
         from bugs where repo_id = any($1) order by created_at, id",
    )
    .bind(&repos)
    .fetch_all(pool)
    .await?;
    let mut bugs = vec![];
    let mut bug_ids: Vec<i64> = vec![];
    for r in &rows {
        let repo_id: i64 = r.try_get("repo_id")?;
        let body: String = r.try_get("body")?;
        let issue: i32 = r.try_get("issue_number")?;
        let own = || features.iter().filter(|f| f.repo_id == repo_id);
        let line = own().find_map(|f| {
            let start = body.find(&marker(f.issue))?;
            body[start..].lines().next()
        });
        let from_accept = own().any(|f| f.bug_issues.contains(&issue));
        if line.is_none() && !from_accept {
            continue;
        }
        bug_ids.push(r.try_get("id")?);
        bugs.push(Bug {
            issue,
            state: r.try_get("state")?,
            created_s: r.try_get("created_s")?,
            updated_s: r.try_get("updated_s")?,
            marker: line.unwrap_or_default().trim().to_string(),
            from_accept,
        });
    }

    let runs: Vec<(i64, Option<i64>, Option<i64>)> = sqlx::query_as(
        "select id, feature_id, bug_id from step_runs
         where feature_id = any($1) or bug_id = any($2)",
    )
    .bind(features.iter().map(|f| f.id).collect::<Vec<_>>())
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
         from inbox_items order by id",
    )
    .fetch_all(pool)
    .await?;
    let mut touches = vec![];
    let mut before_built = 0;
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
            let after = f.built_s.is_some_and(|b| at > b);
            before_built += usize::from(!after);
            after
        } else {
            on_bug
                // A design PR's decision items name their repository, not a feature.
                || repo_id.is_some_and(|r| repos.contains(&r))
                    && first_built.is_some_and(|b| at > b)
        };
        if counted {
            touches.push(Touch {
                subject,
                kind: r.try_get("kind")?,
                title: r.try_get("title")?,
                answered: r.try_get("answered")?,
                on_bug,
            });
        }
    }

    Ok(Report {
        id,
        name: m.try_get("name")?,
        state: m.try_get("state")?,
        now_s: m.try_get("now_s")?,
        closed_s: m.try_get("closed_s")?,
        reopened_s: m.try_get("reopened_s")?,
        features,
        break_s,
        bugs,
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
            (Verdict::Fail, format!("#{} {:.3} pu", f.issue, f.accept_pu))
        } else if f.state != "accepted" || f.accept_runs == 0 || f.accept_unknown > 0 {
            (Verdict::NotMeasured, format!("#{} not measured", f.issue))
        } else {
            (Verdict::Pass, format!("#{} {:.3} pu", f.issue, f.accept_pu))
        }
    });
    let (v, t): (Vec<_>, Vec<_>) = each.unzip();
    item(
        "Accept cost at most 0.15 pu per feature",
        worst(v.into_iter()),
        t.join(", "),
    )
}

fn accept_time_item(r: &Report) -> BarItem {
    let each = r.features.iter().map(|f| {
        let Some(built) = f.built_s else {
            return (Verdict::NotMeasured, format!("#{} not built", f.issue));
        };
        let spent = f.accepted_s.unwrap_or(r.now_s) - built;
        let late = spent / 60.0 > BAR_ACCEPT_MINUTES;
        match f.accepted_s {
            _ if late => (Verdict::Fail, format!("#{} {}", f.issue, mins(spent))),
            Some(_) => (Verdict::Pass, format!("#{} {}", f.issue, mins(spent))),
            None => (Verdict::NotMeasured, format!("#{} not accepted", f.issue)),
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
    if r.reopened_s.is_some() {
        return item(
            name,
            Verdict::NotMeasured,
            "reopened since; the first close time is not stored",
        );
    }
    let spent = r.closed_s.unwrap_or(r.now_s) - last;
    let late = spent / 60.0 > BAR_CLOSE_MINUTES;
    let (verdict, measured) = match r.closed_s {
        Some(_) if late => (Verdict::Fail, mins(spent)),
        Some(_) => (Verdict::Pass, mins(spent.max(0.0))),
        None if late => (Verdict::Fail, format!("still open after {}", mins(spent))),
        None => (Verdict::NotMeasured, "not closed yet".into()),
    };
    item(name, verdict, measured)
}

/// The bugs bureau42 recorded after the break reached `main`, without the Accept step's own.
fn break_bugs(r: &Report) -> Vec<&Bug> {
    match r.break_s {
        Some(b) => r
            .bugs
            .iter()
            .filter(|x| x.created_s >= b && !x.from_accept)
            .collect(),
        None => vec![],
    }
}

fn monitor_item(r: &Report) -> BarItem {
    let name = "seeded break found within 15 minutes, one bug, no duplicate";
    let Some(broke) = r.break_s else {
        return item(name, Verdict::NotMeasured, "no seeded break recorded");
    };
    let bugs = break_bugs(r);
    let Some(first) = bugs.first() else {
        // Not a FAIL: nothing on record says the monitor ran (it is G4 B5).
        let since = mins(r.now_s - broke);
        return item(
            name,
            Verdict::NotMeasured,
            format!("no bug {since} after the break; no monitor run is recorded"),
        );
    };
    let found = first.created_s - broke;
    let mut markers: Vec<&str> = bugs.iter().map(|b| b.marker.as_str()).collect();
    markers.sort_unstable();
    markers.dedup();
    let pass = bugs.len() == 1 && found / 60.0 <= BAR_MONITOR_MINUTES;
    item(
        name,
        if pass { Verdict::Pass } else { Verdict::Fail },
        format!(
            "found after {}; {} bug(s), {} duplicate(s)",
            mins(found),
            bugs.len(),
            bugs.len() - markers.len()
        ),
    )
}

fn reopen_item(r: &Report) -> BarItem {
    let name = "milestone open while the bug is open, closed after the fix, no touch";
    let bugs = break_bugs(r);
    let (Some(broke), false) = (r.break_s, bugs.is_empty()) else {
        return item(name, Verdict::NotMeasured, "no bug from a seeded break");
    };
    let Some(reopened) = r.reopened_s.filter(|t| *t >= broke) else {
        return item(name, Verdict::Fail, "the milestone did not reopen");
    };
    if bugs.iter().any(|b| b.state != "done") {
        return match r.closed_s {
            Some(_) => item(name, Verdict::Fail, "closed while the bug is open"),
            None => item(name, Verdict::NotMeasured, "the bug is not fixed yet"),
        };
    }
    // `updated_at` of a `done` bug is when its fix was seen merged.
    let fixed = bugs.iter().map(|b| b.updated_s).fold(broke, f64::max);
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
        "reopened {} after the break, closed {} after the fix{}",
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
    let _ = writeln!(w, "milestone {} {}", r.id, r.name);
    let _ = writeln!(w, "state: {}", r.state);
    for f in &r.features {
        let accept = f.accept_state.as_deref().map_or_else(String::new, |s| {
            format!(" (accept: {s}, {} red round(s))", f.red_rounds)
        });
        let _ = writeln!(w, "  #{} [{}] {}{accept}", f.issue, f.state, f.title);
    }
    for b in &r.bugs {
        let _ = writeln!(w, "  bug #{} [{}] {}", b.issue, b.state, b.marker);
    }
    let _ = writeln!(
        w,
        "touches: {} (from each feature's built on; {} earlier item(s) not counted)",
        r.touches.len(),
        r.before_built
    );
    for t in &r.touches {
        let _ = writeln!(w, "  - {} [{}] {}", t.subject, t.kind, t.title);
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
        .with_context(|| format!("report for milestone {id}"))?;
    Ok(render(&r))
}
