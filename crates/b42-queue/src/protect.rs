//! Protected paths (G5.Q2 A, SYS-62, ADR-0021): a pull request that touches an `ask` path of
//! `bureau42.toml` merges only after the owner's word in the Inbox. Enforced here, in the merge
//! queue, so that no way into the default branch goes around it.

use crate::forge::{Diff, PrInfo};
use crate::migrations;
use anyhow::Result;
use b42_bug::policy::Policy;
use b42_inbox::diff_fingerprint;
use b42_inbox::store::{SEND_BACK, answered_by, cut_body};
use sqlx::PgPool;
use std::collections::BTreeSet;

const APPROVE: &str = "approve";
const DROP: &str = "drop";
/// The most lines of the pull request's description an item shows.
const SUMMARY_LINES: usize = 15;

/// What a diff changes under the protected paths.
pub(crate) struct Protected {
    /// The paths, old and new ones of a rename.
    paths: Vec<String>,
    /// Their content at the head: an approval holds only as long as this is the same, so a
    /// head that moved without touching them needs no second one.
    pub fingerprint: String,
    /// The whole diff: bureau42's approval holds only as long as this is the same
    /// (ADR-0035 point 7). `None` for a cut diff, which no such approval covers.
    whole: Option<String>,
}

/// `Err`: the diff touches a `never` path, which wins over `ask`. `added` are the migrations
/// main does not have: their number is no part of what the owner approves (bug #173).
pub(crate) fn judge(
    policy: &Policy,
    diff: &Diff,
    head: &str,
    added: &BTreeSet<String>,
) -> Result<Option<Protected>, String> {
    // (path, blob at the head)
    let changed: Vec<(&str, &str)> = diff
        .files
        .iter()
        .flat_map(|f| {
            let old = f.previous.as_deref().map(|p| (p, "-"));
            old.into_iter()
                .chain([(f.path.as_str(), f.blob.as_deref().unwrap_or("-"))])
        })
        .collect();
    let never: Vec<&str> = changed
        .iter()
        .map(|c| c.0)
        .filter(|p| policy.is_never_path(p))
        .collect();
    if !never.is_empty() {
        return Err(format!("touches never paths: {}", never.join(", ")));
    }
    if !diff.complete {
        // A cut list cannot be judged: `never` refuses it, `ask` asks for every new head.
        if !policy.never.is_empty() {
            return Err("too many files to check against the never paths".into());
        }
        return Ok(Some(Protected {
            paths: vec!["(too many files to list: any of them may be protected)".into()],
            fingerprint: format!("head {head}"),
            whole: None,
        }));
    }
    let mut hit: Vec<(&str, &str)> = changed
        .into_iter()
        .filter(|c| policy.is_ask_path(c.0))
        .collect();
    hit.sort_unstable();
    let unnumbered = migrations::unnumbered(added);
    let mut content: Vec<String> = hit
        .iter()
        .map(|(p, b)| format!("{} {b}\n", unnumbered.get(*p).map_or(*p, String::as_str)))
        .collect();
    content.sort_unstable();
    Ok((!hit.is_empty()).then(|| Protected {
        paths: hit.iter().map(|c| c.0.to_owned()).collect(),
        fingerprint: content.concat(),
        whole: Some(whole(diff)),
    }))
}

/// The fingerprint of every file the diff changes.
fn whole(diff: &Diff) -> String {
    let files: Vec<(&str, Option<&str>)> = diff
        .files
        .iter()
        .flat_map(|f| {
            let old = f.previous.as_deref().map(|p| (p, None));
            old.into_iter()
                .chain([(f.path.as_str(), f.blob.as_deref())])
        })
        .collect();
    diff_fingerprint(&files)
}

/// The owner's approval of `old` holds for `new`: the queue itself made the one from the
/// other, by giving migrations new numbers.
pub(crate) async fn carry(pool: &PgPool, repo: i64, pr: i32, old: &str, new: &str) -> Result<()> {
    sqlx::query(
        "update queue_entries e set ask_fingerprint = $4 from inbox_items i
         where i.id = e.ask_item_id and e.repo_id = $1 and e.pr_number = $2
           and e.ask_fingerprint = $3 and i.answer = $5",
    )
    .bind(repo)
    .bind(pr)
    .bind(old)
    .bind(new)
    .bind(APPROVE)
    .execute(pool)
    .await?;
    Ok(())
}

/// Is this content of this pull request approved, on this entry or an earlier one? The
/// owner's approval, or a decision they kept, is judged by the protected files. bureau42's
/// own also needs the whole diff to be the one in its record; an undone one never counts.
pub(crate) async fn approved(pool: &PgPool, repo: i64, pr: i32, p: &Protected) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "select exists (select 1 from queue_entries e join inbox_items i on i.id = e.ask_item_id
         where e.repo_id = $1 and e.pr_number = $2 and e.ask_fingerprint = $3 and i.answer = $4
           and (i.answered_by = 'owner' or exists (
             select 1 from auto_decisions d where d.item_id = i.id
               and not exists (select 1 from auto_undos u where u.decision = d.number)
               and (d.review = 'kept' or (d.review is null and d.fingerprint = $5)))))",
    )
    .bind(repo)
    .bind(pr)
    .bind(&p.fingerprint)
    .bind(APPROVE)
    .bind(&p.whole)
    .fetch_one(pool)
    .await?)
}

/// A refusal, with the words for who refused.
pub(crate) enum Refusal {
    SentBack { by: String, note: String },
    Dropped { by: String },
}

pub(crate) async fn refusal(pool: &PgPool, entry: i64) -> Result<Option<Refusal>> {
    let row: Option<(i64, Option<String>, Option<String>)> = sqlx::query_as(
        "select i.id, i.answer, i.note from queue_entries e
         join inbox_items i on i.id = e.ask_item_id where e.id = $1",
    )
    .bind(entry)
    .fetch_optional(pool)
    .await?;
    let Some((item, Some(answer), note)) = row else {
        return Ok(None);
    };
    if answer != SEND_BACK && answer != DROP {
        return Ok(None);
    }
    let by = answered_by(pool, item).await?.words;
    Ok(Some(if answer == DROP {
        Refusal::Dropped { by }
    } else {
        Refusal::SentBack {
            by,
            note: note.unwrap_or_default(),
        }
    }))
}

/// Close the open item of an entry that no longer waits.
pub(crate) async fn withdraw(pool: &PgPool, entry: i64, why: &str) -> Result<()> {
    sqlx::query(
        "update inbox_items set answer = $2, note = $3, answered_at = now()
         where answer is null and id = (select ask_item_id from queue_entries where id = $1)",
    )
    .bind(entry)
    .bind(DROP)
    .bind(why)
    .execute(pool)
    .await?;
    Ok(())
}

/// The inbox subject, in the form the lane of the branch uses, so that reports count it.
fn subject(repo: &str, branch: &str, pr: i32) -> String {
    let parts: Vec<&str> = branch.split('/').collect();
    match parts.as_slice() {
        ["bug", n] => format!("bug #{n}"),
        ["story", n, id] => format!("feature #{n} story {id}"),
        ["accept", n] => format!("feature #{n} acceptance"),
        ["feature", n] => format!("feature #{n}"),
        _ => format!("{repo} PR #{pr}"),
    }
}

/// For a story's pull request, what `drop` means for the stories after it; else nothing.
async fn story_warning(pool: &PgPool, repo: i64, branch: &str) -> Result<String> {
    let parts: Vec<&str> = branch.split('/').collect();
    let ["story", n, id] = parts.as_slice() else {
        return Ok(String::new());
    };
    let Ok(n) = n.parse::<i32>() else {
        return Ok(String::new());
    };
    let feature: Option<i64> =
        sqlx::query_scalar("select id from features where repo_id = $1 and issue_number = $2")
            .bind(repo)
            .bind(n)
            .fetch_optional(pool)
            .await?;
    let Some(feature) = feature else {
        return Ok(String::new());
    };
    let warning = b42_store::dependants::drop_warning(pool, feature, id).await?;
    Ok(format!("{warning}\n\n"))
}

/// Raise the item and leave the entry `queued`, waiting for it. Returns subject and title.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn ask(
    pool: &PgPool,
    repo_id: i64,
    repo: &str,
    github: &str,
    entry: i64,
    pr: i32,
    info: &PrInfo,
    p: &Protected,
) -> Result<Option<(String, String)>> {
    let subject = subject(repo, &info.head_ref, pr);
    let title = format!("Protected paths in {repo} #{pr}: {}", info.title);
    let summary: Vec<&str> = info.body.lines().take(SUMMARY_LINES).collect();
    let warning = story_warning(pool, repo_id, &info.head_ref).await?;
    let body = cut_body(&format!(
        "The pull request \"{}\" ({}) is green and changes protected paths. It merges only on \
         your word.\n\nhttps://github.com/{github}/pull/{pr}\n\nProtected paths touched:\n{}\n\
         Summary:\n{}\n\n{warning}What each option does:\n\
         - {APPROVE}: merge it; a later change to these files, on the branch or from main, \
         asks again\n\
         - {SEND_BACK}: your note goes back to the step as new input\n\
         - {DROP}: close the pull request\n",
        info.title,
        info.head_ref,
        p.paths
            .iter()
            .map(|p| format!("- {p}\n"))
            .collect::<String>(),
        summary.join("\n"),
    ));
    let options = vec![APPROVE.to_owned(), SEND_BACK.to_owned(), DROP.to_owned()];
    let mut tx = pool.begin().await?;
    let item: i64 = sqlx::query_scalar(
        "insert into inbox_items (kind, subject, title, body, options, repo_id)
         values ('exception', $1, $2, $3, $4, $5) returning id",
    )
    .bind(&subject)
    .bind(&title)
    .bind(body)
    .bind(options)
    .bind(repo_id)
    .fetch_one(&mut *tx)
    .await?;
    let updated = sqlx::query(
        "update queue_entries set state = 'queued', ask_item_id = $2, ask_fingerprint = $3,
         detail = $4, updated_at = now() where id = $1 and state <> 'cancelled'",
    )
    .bind(entry)
    .bind(item)
    .bind(&p.fingerprint)
    .bind(format!("waiting for the owner (inbox #{item})"))
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Ok(None);
    }
    tx.commit().await?;
    Ok(Some((subject, title)))
}
