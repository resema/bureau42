//! `b42 demo reset`, `b42 demo seed` (SYS-13) and `b42 demo seed-feature` (SYS-27).

use crate::forge::Forge;
use crate::git::Remote;
use crate::{refuse, seeds};
use anyhow::{Context, Result};
use sqlx::PgPool;

pub const CLOSE_COMMENT: &str = "Closed by b42 demo reset.";
pub const SEED_COMMIT_MESSAGE: &str = "Demo start";
const BUG_LABEL: &str = "bug";
const FEATURE_LABEL: &str = crate::feature::FEATURE_LABEL;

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

/// Remove the repo's step runs, bugs, features, queue entries and inbox items; keep the repo row.
/// `repo` is `owner/name`, the registered repo's `github`, not its short name.
pub async fn clear_live_state(pool: &PgPool, repo: &str) -> Result<()> {
    let mut tx = pool.begin().await.context("database")?;
    // The lanes' Inbox items carry no repo_id; they hang off their bug, feature,
    // story or Accept row, so they go before those. `decision_items` references
    // its item, so it goes in the same statement.
    for sql in [
        "with repo as (select id from repos where github = $1), \
         feats as (select id, inbox_item_id from features where repo_id in (select id from repo)), \
         decisions as (delete from decision_items where repo_id in (select id from repo) \
                       returning inbox_item_id) \
         delete from inbox_items where repo_id in (select id from repo) or id in ( \
             select inbox_item_id from decisions \
             union all select inbox_item_id from bugs where repo_id in (select id from repo) \
             union all select inbox_item_id from feats \
             union all select inbox_item_id from stories \
                 where feature_id in (select id from feats) \
             union all select inbox_item_id from accepts \
                 where feature_id in (select id from feats))",
        "delete from step_runs where bug_id in \
         (select b.id from bugs b join repos r on r.id = b.repo_id where r.github = $1)",
        "delete from step_runs where feature_id in \
         (select f.id from features f join repos r on r.id = f.repo_id where r.github = $1)",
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
    forge.ensure_label(repo, FEATURE_LABEL)?;
    let body = format!("{}\n\n{marker}", idea.body);
    let issue = forge.create_issue(repo, &idea.title, &body, FEATURE_LABEL)?;
    Ok(format!(
        "seed-feature {n}: issue #{} {}",
        issue.number, issue.url
    ))
}
