//! What feature intake needs from the forge.

use anyhow::Result;
use async_trait::async_trait;
use b42_bug::ports::Step;
use b42_bug::ports::{Issue, RepoRef};
use b42_inbox::{Answered, Author, author_words, store};
use b42_store::agent_choice::Target;
use sqlx::PgPool;
use std::pin::Pin;

/// Why a run of a step would wait now, or nothing (#190, SYS-122).
///
/// The method has the form `#[async_trait]` expands to, so it is usable as `dyn StepGate` and
/// an `#[async_trait] impl` fits it.
pub trait StepGate: Send + Sync {
    /// `Some(reason)`: a run of `step` would wait for it. Records no run.
    fn waits<'life0, 'async_trait>(
        &'life0 self,
        step: Step,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait;

    /// [`StepGate::waits`] for the run of one feature, story or bug: the gate judges the limit
    /// of the agent chosen for it (F407). Default: the step alone.
    fn waits_of<'life0, 'async_trait>(
        &'life0 self,
        step: Step,
        _of: Target,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        self.waits(step)
    }
}

/// What the feature lane needs to carry out an undo (ADR-0034).
///
/// The methods have the form `#[async_trait]` expands to, as [`StepGate`]'s.
pub trait UndoHost: Send + Sync {
    /// One pull request that reverts `merged` (oldest first), from `undo/<decision>`.
    fn revert<'life0, 'life1, 'life2, 'async_trait>(
        &'life0 self,
        repo: &'life1 RepoRef,
        decision: i64,
        merged: &'life2 [b42_auto::undo::MergedPull],
    ) -> Pin<Box<dyn Future<Output = Result<b42_auto::undo::Revert>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        'life2: 'async_trait,
        Self: 'async_trait;

    /// Remove a running container.
    fn remove_container<'life0, 'life1, 'async_trait>(
        &'life0 self,
        container: &'life1 str,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait;

    /// Nothing was merged: the remote `branch` goes back to the judged commit `head`.
    fn restore_branch<'life0, 'life1, 'life2, 'life3, 'async_trait>(
        &'life0 self,
        repo: &'life1 RepoRef,
        branch: &'life2 str,
        head: &'life3 str,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        'life2: 'async_trait,
        'life3: 'async_trait,
        Self: 'async_trait;

    /// After a revert: `branch` starts afresh from the default branch, with the change of the
    /// judged commit `head` applied again.
    fn reapply_branch<'life0, 'life1, 'life2, 'life3, 'async_trait>(
        &'life0 self,
        repo: &'life1 RepoRef,
        branch: &'life2 str,
        head: &'life3 str,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        'life2: 'async_trait,
        'life3: 'async_trait,
        Self: 'async_trait;
}

#[async_trait]
pub trait FeatureForge: Send + Sync {
    /// Open issues (not pull requests) labelled `feature`.
    async fn open_features(&self, repo: &RepoRef) -> Result<Vec<Issue>>;

    /// Whether the current title of issue `number` is the owner's (#183, #260).
    async fn title_by_owner(&self, _repo: &RepoRef, _number: i32) -> Result<bool> {
        Ok(true)
    }

    /// Tell the owner about a new Inbox item.
    async fn notify(&self, _title: &str, _body: &str) {}
}

/// The owner's answer to an Inbox item: one of its options and the note that
/// went with it (SYS-20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub option: String,
    pub note: Option<String>,
}

/// An [`Answer`] and who gave it (F179, arc42 08 "Who answered").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredAnswer {
    pub option: String,
    pub note: Option<String>,
    pub author: Answered,
}

impl AuthoredAnswer {
    /// The note, unless there is none or it is blank.
    pub(crate) fn note(&self) -> Option<&str> {
        self.note.as_deref().filter(|t| !t.trim().is_empty())
    }

    /// `note` as a step's new input: bureau42's names its author.
    pub(crate) fn passed_on(&self, note: &str) -> String {
        if self.author.unconfirmed {
            format!("{}: {note}", self.author.words)
        } else {
            note.to_owned()
        }
    }

    /// The new input of the rerun that a `retry` causes: `detail` and the note. bureau42 is
    /// named even without a note, so the decision number makes the input new (SYS-9).
    pub(crate) fn retry_input(&self, detail: String) -> String {
        let words = &self.author.words;
        match (self.author.unconfirmed, self.note()) {
            (true, Some(note)) => format!("{detail}\n\nRetry answered by {words}. Note:\n{note}"),
            (true, None) => format!("{detail}\n\nRetry answered by {words}."),
            (false, Some(note)) => format!("{detail}\n\nOwner's note:\n{note}"),
            (false, None) => detail,
        }
    }
}

/// The new input after the merge queue sent a pull request back with `detail` (SYS-62). A
/// detail of bureau42 names its author already.
pub(crate) fn sent_back(detail: &str) -> String {
    if b42_bug::prompts::by_bureau42(detail) {
        format!("The pull request was sent back. {detail}")
    } else {
        format!("The owner sent the pull request back: {detail}")
    }
}

/// Does `input`, as [`AuthoredAnswer::retry_input`] wrote it, hold the note of a `retry`?
pub(crate) fn holds_retry_note(input: &str) -> bool {
    input.contains("Owner's note:")
        || (input.contains("Retry answered by ") && input.contains(". Note:\n"))
}

/// The answer to `item` with its author, as the lanes read it. An Inbox that passes no author
/// on (the daemon's) leaves it to the item's row; the words it put in front of bureau42's note
/// are taken off again.
pub(crate) async fn read_answer(
    inbox: &dyn FeatureInbox,
    pool: &PgPool,
    item: i64,
) -> Result<Option<AuthoredAnswer>> {
    let Some(mut a) = inbox.answer_with_author(item).await? else {
        return Ok(None);
    };
    if !a.author.unconfirmed {
        match store::answered_by(pool, item).await {
            Ok(by) if by.unconfirmed => {
                let prefix = format!("{}: ", by.words);
                a.note = a
                    .note
                    .map(|n| n.strip_prefix(&prefix).map(str::to_owned).unwrap_or(n));
                a.author = by;
            }
            // No row: an Inbox that is not the database's.
            Ok(_) | Err(sqlx::Error::RowNotFound) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(Some(a))
}

/// The Inbox as the feature lane uses it: items of kind `intent` (T1) and
/// `exception`, answers with their note.
#[async_trait]
pub trait FeatureInbox: Send + Sync {
    /// Raise an item; returns its id.
    async fn raise(
        &self,
        kind: &str,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> Result<i64>;
    /// The owner's answer, if given.
    async fn answer(&self, item: i64) -> Result<Option<Answer>>;
    /// [`Self::answer`] with its author. The default names the owner.
    async fn answer_with_author(&self, item: i64) -> Result<Option<AuthoredAnswer>> {
        Ok(self.answer(item).await?.map(|a| AuthoredAnswer {
            option: a.option,
            note: a.note,
            author: Answered {
                words: author_words(Author::Owner),
                unconfirmed: false,
            },
        }))
    }
    /// Show the toast of an item that is already inserted (SYS-11).
    async fn toast(&self, _item: i64) -> Result<()> {
        Ok(())
    }
}

/// What the design pull request needs beyond the bug lane's `CodeHost`.
#[async_trait]
pub trait DesignHost: Send + Sync {
    /// Comment on the pull request, then close it without merging.
    async fn close_pr(&self, repo: &RepoRef, pr: i32, comment: &str) -> Result<()>;
    /// Delete the remote branch `branch` (a dropped story; best effort: absent is no error).
    async fn delete_branch(&self, repo: &RepoRef, branch: &str) -> Result<()>;
}
