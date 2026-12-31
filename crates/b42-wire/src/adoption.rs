//! Intake takes only the text bureau42 accepts (ADR-0065): each open issue is read once, the
//! rule judges that answer, and that answer's title and body are handed on.

use crate::github::GitHub;
use anyhow::{Context, Result};
use b42_bug::adoption::{Adoption, Change, IssueText, accepted};
use b42_bug::ports::{Issue, RepoRef};
use b42_gh::issue;
use b42_store::adoptions;

/// Why an issue is left alone: the end of the item's title, and the reason in its body.
struct Refusal {
    reason: &'static str,
    why: String,
}

impl GitHub {
    /// The open issues with `label` whose title and body bureau42 accepts. The owner is told
    /// of each other one. A read that fails takes nothing of its issue; it is an error when no
    /// issue is taken, and else only logged, so that one issue does not hold up the others.
    pub(crate) async fn accepted_issues(&self, repo: &RepoRef, label: &str) -> Result<Vec<Issue>> {
        // ASSUMPTION: bureau42 runs as the account that owns `owner/name`.
        let owner = repo.github.split('/').next().unwrap_or_default();
        let mut out = Vec::new();
        let mut failed = None;
        for listed in self.list_issues(repo, label).await? {
            let number = listed.issue.number;
            // GitHub sends `node_id` with every issue; without it the answer is not whole
            // (#210).
            if !listed.has_id {
                let refusal = Refusal {
                    reason: "not the owner's",
                    why: "GitHub sent no id for it, so it cannot be checked".into(),
                };
                self.tell(repo, number, refusal).await;
                continue;
            }
            let read = match issue::read(&self.gh, &repo.github, number).await {
                Ok(read) => read,
                Err(e) => {
                    eprintln!("b42d: {}: issue #{number} not read: {e:#}", repo.github);
                    failed.get_or_insert(e);
                    continue;
                }
            };
            let text = IssueText {
                title: read.title,
                body: read.body,
                author: read.author,
                created_at: read.created_at,
                changes: read
                    .changes
                    .into_iter()
                    .map(|c| Change {
                        at: c.at,
                        editor: c.editor,
                    })
                    .collect(),
                complete: read.complete,
            };
            let adoption = self.adoption(repo, number).await?;
            if accepted(&text, owner, adoption.as_ref()) {
                self.taken_in(repo, number).await;
                out.push(Issue {
                    number,
                    title: text.title,
                    body: text.body,
                });
            } else {
                self.tell(repo, number, refusal(&text, owner, adoption.is_some()))
                    .await;
            }
        }
        match failed {
            Some(e) if out.is_empty() => Err(e),
            _ => Ok(out),
        }
    }

    /// The owner's adoption of an issue. Without a database none is known.
    async fn adoption(&self, repo: &RepoRef, number: i32) -> Result<Option<Adoption>> {
        let Some((pool, _)) = &self.inbox else {
            return Ok(None);
        };
        let mut conn = pool.acquire().await?;
        adoptions::read(&mut conn, repo.id, number)
            .await
            .context("cannot read the adoption")
    }

    /// Close the open "left alone" item of an accepted issue, and forget that the owner was
    /// told, so that a later change is told again. A failure is logged; the next pass tries
    /// again.
    async fn taken_in(&self, repo: &RepoRef, number: i32) {
        let Some((pool, _)) = &self.inbox else {
            return;
        };
        let done: Result<()> = async {
            let mut tx = pool.begin().await?;
            adoptions::close_left_alone(&mut tx, repo.id, number, "bureau42").await?;
            adoptions::forget_left_alone(&mut tx, repo.id, number).await?;
            tx.commit().await?;
            Ok(())
        }
        .await;
        if let Err(e) = done {
            eprintln!(
                "b42d: {}: item of issue #{number} not closed: {e:#}",
                repo.github
            );
        }
    }

    /// Tell the owner, once, that an issue is left alone. The issue's own text stays out of
    /// the item. A failure is logged; the next pass tries again.
    async fn tell(&self, repo: &RepoRef, number: i32, refusal: Refusal) {
        let Some((pool, notifier)) = &self.inbox else {
            return;
        };
        let title = format!("Issue #{number} is left alone: {}", refusal.reason);
        let added: Result<bool> = async {
            let mut conn = pool.acquire().await?;
            let (recorded, repos): (bool, i64) = sqlx::query_as(
                "select exists (select 1 from bugs where repo_id = $1 and issue_number = $2) \
                 or exists (select 1 from features where repo_id = $1 and issue_number = $2), \
                 (select count(*) from repos)",
            )
            .bind(repo.id)
            .bind(number)
            .fetch_one(&mut *conn)
            .await?;
            let body = item_body(&repo.github, number, &refusal.why, recorded, repos > 1);
            let id = adoptions::raise_left_alone(&mut conn, repo.id, number, &title, &body).await?;
            Ok(id.is_some())
        }
        .await;
        match added {
            Ok(true) => {
                let (n, head) = (notifier.clone(), format!("issue #{number} needs you"));
                let _ = tokio::task::spawn_blocking(move || n.notify(&head, &title)).await;
            }
            Ok(false) => {}
            Err(e) => eprintln!("b42d: {}: {title}: {e:#}", repo.github),
        }
    }
}

/// Why the rule did not accept `text`.
fn refusal(text: &IssueText, owner: &str, adopted: bool) -> Refusal {
    let owners = text
        .author
        .as_deref()
        .is_some_and(|a| a.eq_ignore_ascii_case(owner));
    let (reason, why) = if !text.complete {
        (
            "history not complete",
            "GitHub showed only a part of its changes, so they cannot be checked \
             (`b42 adopt` refuses it while that is so)"
                .into(),
        )
    } else if adopted {
        (
            "changed by another",
            "its title or body changed since you adopted it, and not by you".into(),
        )
    } else if !owners {
        let author = text.author.as_deref().unwrap_or("a deleted account");
        ("not the owner's", format!("written by {author}"))
    } else {
        (
            "changed by another",
            "its title or body was changed by another account".into(),
        )
    };
    Refusal { reason, why }
}

/// The text of the item: it holds what the owner needs to decide (SYS-30).
fn item_body(github: &str, number: i32, why: &str, recorded: bool, many_repos: bool) -> String {
    let url = format!("https://github.com/{github}/issues/{number}");
    let what = if recorded {
        format!(
            "bureau42 does not take the new text of {url}: {why}. The work already recorded \
             goes on and keeps its recorded text. `b42 adopt` replaces that text only if no \
             step has taken it."
        )
    } else {
        format!("bureau42 starts no work for {url}: {why}.")
    };
    let repo = if many_repos {
        format!(" --repo {github}")
    } else {
        String::new()
    };
    format!(
        "{what}\n\nTo accept the issue as it is now, run `b42 adopt {number}{repo}`.\n\n\
         The options:\n\
         - `ok`: close this item. Nothing else changes.\n\
         - `adopted`: set by `b42 adopt`. Answering it by hand adopts nothing."
    )
}
