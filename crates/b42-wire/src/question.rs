//! The withdrawal pass of the questions (arc42 06 "Work that is dropped").

use anyhow::{Context, Result};
use b42_bug::ports::{IssueForge, RepoRef};
use sqlx::PgPool;
use std::collections::HashMap;

/// An open question item, with what the pass needs to know of the work that asked.
#[derive(sqlx::FromRow)]
struct Open {
    item: i64,
    repo: i64,
    name: String,
    github: String,
    default_branch: String,
    /// Of the bug or the feature; a story and an acceptance have their feature's.
    issue: i32,
    /// The work is dropped or done.
    over: bool,
}

/// One pass over every repository: close the open question items of work that is dropped or
/// done, or whose issue is closed, with the answer `cleared`. An issue that cannot be read
/// closes nothing; the next pass reads it again.
pub async fn withdraw(pool: &PgPool, forge: &dyn IssueForge) -> Result<()> {
    // A satisfied story is not done while its question is unsettled (arc42 06 "A held story").
    // ASSUMPTION: the stories and the acceptance of a dropped feature are dropped work.
    let open: Vec<Open> = sqlx::query_as(
        "select q.inbox_item_id as item, r.id as repo, r.name, r.github, r.default_branch, \
         coalesce(b.issue_number, f.issue_number) as issue, \
         coalesce(case \
             when q.bug_id is not null \
                 then b.state = 'done' or (b.state = 'exception' and (b.detail = 'dropped' \
                     or (b.resume_state is null and b.detail like 'dropped: %'))) \
             when q.story_id is not null \
                 then f.state = 'dropped' or s.state in ('shipped', 'dropped') \
             when q.step = 'accept' \
                 then f.state = 'dropped' or a.state in ('accepted', 'dropped') \
             else f.state in ('accepted', 'dropped') \
         end, false) as over \
         from questions q join inbox_items i on i.id = q.inbox_item_id \
         left join bugs b on b.id = q.bug_id \
         left join features f on f.id = q.feature_id \
         left join stories s on s.feature_id = q.feature_id and s.story_id = q.story_id \
         left join accepts a on a.feature_id = q.feature_id \
         join repos r on r.id = coalesce(b.repo_id, f.repo_id) \
         where i.answer is null order by q.inbox_item_id",
    )
    .fetch_all(pool)
    .await
    .context("cannot read the open questions")?;

    // Each issue is read once a pass.
    let mut closed: HashMap<(i64, i32), bool> = HashMap::new();
    for q in open {
        let mut over = q.over;
        if !over {
            over = match closed.get(&(q.repo, q.issue)) {
                Some(known) => *known,
                None => {
                    let repo = RepoRef {
                        id: q.repo,
                        name: q.name,
                        github: q.github,
                        default_branch: q.default_branch,
                    };
                    let read = forge
                        .issue_closed(&repo, q.issue)
                        .await
                        .unwrap_or_else(|e| {
                            eprintln!(
                                "b42d: {}: cannot tell whether issue #{} is closed: {e:#}",
                                repo.github, q.issue
                            );
                            false
                        });
                    closed.insert((q.repo, q.issue), read);
                    read
                }
            };
        }
        if over {
            clear(pool, q.item).await?;
        }
    }
    Ok(())
}

/// Answer `item` with `cleared`, unless the owner answered it meanwhile.
async fn clear(pool: &PgPool, item: i64) -> Result<()> {
    sqlx::query(
        "update inbox_items set options = options || 'cleared'::text, answer = 'cleared', \
         note = 'closed by b42d: the work is dropped or done, or its issue is closed', \
         answered_at = now() where id = $1 and answer is null",
    )
    .bind(item)
    .execute(pool)
    .await
    .context("cannot clear a question")?;
    Ok(())
}
