//! `b42 demo reset`, `b42 demo seed` (SYS-13) and `b42 demo seed-feature` (SYS-27), and for the
//! G4 bar run (B8) `b42 demo seed-milestone` and `b42 demo break`.

use crate::forge::Forge;
use crate::git::Remote;
use crate::{refuse, seeds};
use anyhow::{Context, Result};
use sqlx::PgPool;

pub const CLOSE_COMMENT: &str = "Closed by b42 demo reset.";
pub const SEED_COMMIT_MESSAGE: &str = "Demo start";
const BUG_LABEL: &str = "bug";
const FEATURE_LABEL: &str = crate::feature::FEATURE_LABEL;

/// The seeded milestone of the G4 bar run: its name, its demo sentence and its two prepared ideas
/// (a new function in `model.py`, a printed line in `render.py`, so neither needs the other).
/// ASSUMPTION: the names and the choice of ideas 2 and 3.
pub const MILESTONE_NAME: &str = "Demo: VAT and discounts are clear";
pub const MILESTONE_DEMO: &str = "Staff can split a gross price into net and VAT, \
     and an invoice says which percentage discount it gives.";
pub const MILESTONE_IDEAS: [u32; 2] = [2, 3];

/// The seeded break of the bar run: a block appended to `render.py` that takes the percentage
/// off the discount line again (the scenario of idea 3, [`BREAK_IDEA`]). It wraps whatever
/// `render` the stories left, so it does not depend on their code.
pub const BREAK_BLOCK: &str = include_str!("../../../demo/seeds/break-render.py");
pub const BREAK_FILE: &str = "src/invoice/render.py";
pub const BREAK_IDEA: u32 = 3;
/// The branch name under which the break is noted in `queue_entries`, so the milestone report
/// can read when it reached `main`.
pub const BREAK_BRANCH: &str = "demo/break";
const BREAK_COMMIT_MESSAGE: &str = "Demo change";

/// The remote URL for `owner/name`; `B42_DEMO_REMOTE_URL` overrides it (tests).
pub fn remote_url(repo: &str) -> String {
    std::env::var("B42_DEMO_REMOTE_URL")
        .unwrap_or_else(|_| format!("https://github.com/{repo}.git"))
}

pub fn check_repo_name(repo: &str) -> Result<()> {
    match repo.split_once('/') {
        Some((o, n)) if !o.is_empty() && !n.is_empty() && !n.contains('/') => Ok(()),
        _ => refuse(format!("--repo must look like owner/name, got `{repo}`")),
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Put the demo repository back to its `baseline` tag. Returns the summary line.
pub async fn reset(
    remote: &Remote,
    forge: &dyn Forge,
    pool: &PgPool,
    repo: &str,
    yes: bool,
) -> Result<String> {
    if !yes {
        return refuse("reset destroys the repository's history after baseline; pass --yes");
    }
    check_repo_name(repo)?;
    let Some(baseline) = remote.baseline_commit()? else {
        return refuse(format!(
            "{repo} has no `baseline` tag, so it is not a demo repository"
        ));
    };

    remote.force_main_to_baseline(&baseline)?;

    let mut deleted = 0;
    for b in remote.branches()?.iter().filter(|b| *b != "main") {
        remote.delete_branch(b)?;
        deleted += 1;
    }

    let prs = forge.list_open_prs(repo)?;
    for n in &prs {
        forge.close_pr(repo, *n, CLOSE_COMMENT)?;
    }
    // Every open PR is closed, so the design PRs of `feature/*` branches are
    // covered; their branches went with the branch deletion above.
    let mut issues = forge.list_open_issues_with_label(repo, BUG_LABEL)?;
    issues.extend(forge.list_open_issues_with_label(repo, FEATURE_LABEL)?);
    for n in &issues {
        forge.close_issue(repo, *n, CLOSE_COMMENT)?;
    }

    // Live state goes last: only after GitHub is clean.
    clear_live_state(pool, repo).await?;

    Ok(format!(
        "reset {repo}: main at {}, {} deleted, {} and {} closed",
        &baseline[..7],
        plural(deleted, "branch", "branches"),
        plural(prs.len(), "PR", "PRs"),
        plural(issues.len(), "issue", "issues"),
    ))
}

/// Remove the repo's step runs, bugs, features (with their stories and Accept rows), queue
/// entries, inbox items, what the monitor recorded and the milestones only its features are in;
/// keep the repo row.
/// An Inbox item that cannot be told apart from another repository's stays.
/// `repo` is `owner/name`, the registered repo's `github`, not its short name.
pub async fn clear_live_state(pool: &PgPool, repo: &str) -> Result<()> {
    let mut tx = pool.begin().await.context("database")?;
    // Milestones with a feature of this repo and none of another; read before the features go.
    let milestones: Vec<i64> = sqlx::query_scalar(
        "select f.milestone_id from features f join repos r on r.id = f.repo_id \
         where f.milestone_id is not null group by f.milestone_id \
         having bool_and(r.github = $1)",
    )
    .bind(repo)
    .fetch_all(&mut *tx)
    .await
    .context("database")?;
    // The lanes' Inbox items carry no repo_id; they hang off their bug, feature,
    // story or Accept row, so they go before those. `decision_items` references
    // its item, so it goes in the same statement.
    for sql in [
        // A permission item names only its run, so it goes while the run is still there.
        "delete from inbox_items where kind = 'permission' and subject in ( \
             select 'run ' || s.id from step_runs s \
             left join bugs b on b.id = s.bug_id left join features f on f.id = s.feature_id \
             join repos r on r.id = coalesce(b.repo_id, f.repo_id) where r.github = $1)",
        // An answered item is no longer linked from its row; only its subject names it
        // (`feature #7 ...`, `bug #7`). It goes if this repo has that number, no other
        // repository has it, and the item is not older than the row.
        "delete from inbox_items i using features f join repos r on r.id = f.repo_id \
         where r.github = $1 and i.repo_id is null \
           and i.kind in ('exception', 'intent', 'cut') \
           and (i.subject = 'feature #' || f.issue_number \
                or starts_with(i.subject, 'feature #' || f.issue_number || ' ')) \
           and i.created_at >= f.created_at \
           and not exists (select 1 from features o join repos q on q.id = o.repo_id \
                           where o.issue_number = f.issue_number and q.github <> $1)",
        "delete from inbox_items i using bugs b join repos r on r.id = b.repo_id \
         where r.github = $1 and i.repo_id is null and i.kind = 'exception' \
           and i.subject = 'bug #' || b.issue_number and i.created_at >= b.created_at \
           and not exists (select 1 from bugs o join repos q on q.id = o.repo_id \
                           where o.issue_number = b.issue_number and q.github <> $1)",
        "with repo as (select id from repos where github = $1), \
         feats as (select id, inbox_item_id, rows_item_id from features \
                   where repo_id in (select id from repo)), \
         decisions as (delete from decision_items where repo_id in (select id from repo) \
                       returning inbox_item_id) \
         delete from inbox_items where repo_id in (select id from repo) or id in ( \
             select inbox_item_id from decisions \
             union all select inbox_item_id from bugs where repo_id in (select id from repo) \
             union all select inbox_item_id from feats \
             union all select rows_item_id from feats \
             union all select inbox_item_id from stories \
                 where feature_id in (select id from feats) \
             union all select inbox_item_id from accepts \
                 where feature_id in (select id from feats))",
        "delete from step_runs where bug_id in \
         (select b.id from bugs b join repos r on r.id = b.repo_id where r.github = $1)",
        "delete from step_runs where feature_id in \
         (select f.id from features f join repos r on r.id = f.repo_id where r.github = $1)",
        // `monitor_bugs` rows go with their features (cascade).
        "delete from monitor where repo_id in (select id from repos where github = $1)",
        "delete from stories where feature_id in \
         (select f.id from features f join repos r on r.id = f.repo_id where r.github = $1)",
        "delete from feature_ids where feature_id in \
         (select f.id from features f join repos r on r.id = f.repo_id where r.github = $1)",
        "delete from bugs where repo_id in (select id from repos where github = $1)",
        "delete from features where repo_id in (select id from repos where github = $1)",
        "delete from queue_entries where repo_id in (select id from repos where github = $1)",
    ] {
        sqlx::query(sql)
            .bind(repo)
            .execute(&mut *tx)
            .await
            .context("database")?;
    }
    sqlx::query("delete from milestones where id = any($1)")
        .bind(&milestones)
        .execute(&mut *tx)
        .await
        .context("database")?;
    tx.commit().await.context("database")?;
    Ok(())
}

/// Introduce seeded bug `n` on the baseline and open its issue. Returns the output line.
pub fn seed(remote: &Remote, forge: &dyn Forge, repo: &str, n: u32, yes: bool) -> Result<String> {
    let Some(seed) = seeds::seed(n)? else {
        return refuse(format!("there is no seed {n}; seeds are 1 to 3"));
    };
    if !yes {
        return refuse("seed pushes to main and opens an issue; pass --yes");
    }
    check_repo_name(repo)?;
    let Some(baseline) = remote.baseline_commit()? else {
        return refuse(format!(
            "{repo} has no `baseline` tag, so it is not a demo repository"
        ));
    };
    if remote.main_commit()?.as_deref() != Some(baseline.as_str()) {
        return refuse("main is not at baseline; run b42 demo reset first");
    }

    remote.commit_patch_to_main(seed.patch, SEED_COMMIT_MESSAGE)?;

    forge.ensure_label(repo, BUG_LABEL)?;
    let issue = forge.create_issue(repo, &seed.title, &seed.body, BUG_LABEL)?;
    Ok(format!("seed {n}: issue #{} {}", issue.number, issue.url))
}

/// The hidden line `seed-feature` appends to the issue body; it is how a
/// later run recognises the idea even if someone edits the title.
pub fn seed_marker(n: u32) -> String {
    format!("<!-- b42-seed-feature: {n} -->")
}

/// Refuse when bureau42's database holds a feature for prepared idea `n` on
/// `repo` that is not `dropped`. Matches on the idea's exact title or its marker.
pub async fn check_no_live_feature(pool: &PgPool, repo: &str, n: u32) -> Result<()> {
    let idea = seeds::feature_idea(n)?;
    let found: Option<(i32, String)> = sqlx::query_as(
        "select f.issue_number, f.state from features f join repos r on r.id = f.repo_id \
         where r.github = $1 and f.state <> 'dropped' \
           and (f.title = $2 or position($3 in f.body) > 0) \
         order by f.id limit 1",
    )
    .bind(repo)
    .bind(&idea.title)
    .bind(seed_marker(n))
    .fetch_optional(pool)
    .await
    .context("database")?;
    match found {
        Some((issue, state)) => refuse(format!(
            "idea {n} is already feature #{issue} ({state}) in bureau42; \
             drop that feature first, or run b42 demo reset"
        )),
        None => Ok(()),
    }
}

/// File prepared feature idea `n` as an issue labelled `feature`. Returns the output line.
/// Refuses when an open `feature` issue already carries the idea (same title or marker).
pub fn seed_feature(forge: &dyn Forge, repo: &str, n: u32) -> Result<String> {
    let idea = seeds::feature_idea(n)?;
    check_repo_name(repo)?;
    let marker = seed_marker(n);
    if let Some(i) = forge
        .list_open_issue_texts(repo, FEATURE_LABEL)?
        .iter()
        .find(|i| i.title.trim() == idea.title || i.body.contains(&marker))
    {
        return refuse(format!(
            "idea {n} is already filed as issue #{} ({}); close it, or run b42 demo reset, \
             or drop the existing feature",
            i.number, i.title
        ));
    }
    Ok(file_idea(forge, repo, n)?.1)
}

/// File idea `n` and return the issue number and the output line.
fn file_idea(forge: &dyn Forge, repo: &str, n: u32) -> Result<(u64, String)> {
    let idea = seeds::feature_idea(n)?;
    forge.ensure_label(repo, FEATURE_LABEL)?;
    let body = format!("{}\n\n{}", idea.body, seed_marker(n));
    let issue = forge.create_issue(repo, &idea.title, &body, FEATURE_LABEL)?;
    Ok((
        issue.number,
        format!("seed-feature {n}: issue #{} {}", issue.number, issue.url),
    ))
}

/// File the two ideas of the seeded milestone, record them as features (as the daemon's intake
/// would, which then skips them) and put them in the milestone. Returns the output lines.
/// Needs the database: a milestone lives nowhere else.
pub async fn seed_milestone(forge: &dyn Forge, pool: &PgPool, repo: &str) -> Result<String> {
    check_repo_name(repo)?;
    let repo_id = repo_id(pool, repo).await?;
    let existing: Option<(i64, i64)> = sqlx::query_as(
        "select m.id, (select count(*) from features f where f.milestone_id = m.id) \
         from milestones m where m.name = $1",
    )
    .bind(MILESTONE_NAME)
    .fetch_optional(pool)
    .await
    .context("database")?;
    if let Some((id, features)) = existing
        && features > 0
    {
        return refuse(format!(
            "milestone {} `{MILESTONE_NAME}` exists and has {features} feature(s); \
             run b42 demo reset",
            b42_feature::names::milestone(id)
        ));
    }
    // Both ideas are checked before the first issue is filed.
    let open = forge.list_open_issue_texts(repo, FEATURE_LABEL)?;
    for n in MILESTONE_IDEAS {
        check_no_live_feature(pool, repo, n).await?;
        let title = seeds::feature_idea(n)?.title;
        if let Some(i) = open
            .iter()
            .find(|i| i.title.trim() == title || i.body.contains(&seed_marker(n)))
        {
            return refuse(format!(
                "idea {n} is already filed as issue #{}; close it, or run b42 demo reset",
                i.number
            ));
        }
    }
    let mut lines = vec![];
    let mut features = vec![];
    for n in MILESTONE_IDEAS {
        let idea = seeds::feature_idea(n)?;
        let (issue, line) = file_idea(forge, repo, n)?;
        lines.push(line);
        let number = i32::try_from(issue).context("issue number out of range")?;
        let body = format!("{}\n\n{}", idea.body, seed_marker(n));
        b42_feature::store::insert_new(pool, repo_id, number, &idea.title, &body).await?;
        let id: i64 =
            sqlx::query_scalar("select id from features where repo_id = $1 and issue_number = $2")
                .bind(repo_id)
                .bind(number)
                .fetch_one(pool)
                .await
                .context("database")?;
        features.push(id);
    }
    let milestone = match existing {
        Some((id, _)) => {
            for f in &features {
                b42_feature::milestone::add(pool, id, *f).await?;
            }
            id
        }
        None => {
            b42_feature::milestone::create_with(pool, MILESTONE_NAME, MILESTONE_DEMO, &features)
                .await?
        }
    };
    lines.push(format!(
        "milestone: {} {MILESTONE_NAME}",
        b42_feature::names::milestone(milestone)
    ));
    Ok(lines.join("\n"))
}

async fn repo_id(pool: &PgPool, repo: &str) -> Result<i64> {
    let id: Option<i64> = sqlx::query_scalar("select id from repos where github = $1")
        .bind(repo)
        .fetch_optional(pool)
        .await
        .context("database")?;
    match id {
        Some(id) => Ok(id),
        None => refuse(format!("{repo} is not registered; use b42 repo add")),
    }
}

/// Push the seeded break to `main` and note the time in `queue_entries`. It is a direct push, not
/// a queued pull request: the demo's CI runs the acceptance tests, so the queue would refuse it.
pub async fn seed_break(remote: &Remote, pool: &PgPool, repo: &str, yes: bool) -> Result<String> {
    if !yes {
        return refuse("break pushes a failing change to main; pass --yes");
    }
    check_repo_name(repo)?;
    if remote.baseline_commit()?.is_none() {
        return refuse(format!(
            "{repo} has no `baseline` tag, so it is not a demo repository"
        ));
    }
    let repo_id = repo_id(pool, repo).await?;
    let accepted: bool = sqlx::query_scalar(
        "select exists (select 1 from features where repo_id = $1 and state = 'accepted' \
         and position($2 in body) > 0)",
    )
    .bind(repo_id)
    .bind(seed_marker(BREAK_IDEA))
    .fetch_one(pool)
    .await
    .context("database")?;
    if !accepted {
        return refuse(format!(
            "idea {BREAK_IDEA} is not an accepted feature of {repo}; there is nothing to break"
        ));
    }
    let sha =
        remote.append_to_main(BREAK_FILE, "def render(", BREAK_BLOCK, BREAK_COMMIT_MESSAGE)?;
    sqlx::query(
        "insert into queue_entries (repo_id, pr_number, branch, state, merged_sha, detail) \
         values ($1, 0, $2, 'merged', $3, 'pushed by b42 demo break, not through the queue')",
    )
    .bind(repo_id)
    .bind(BREAK_BRANCH)
    .bind(&sha)
    .execute(pool)
    .await
    .with_context(|| format!("the break is on main ({sha}) but was not noted in the database"))?;
    Ok(format!("break: {} on main of {repo}", &sha[..7]))
}
