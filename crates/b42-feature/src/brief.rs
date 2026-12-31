//! The brief on a feature's design pull request and the newest handoff in Postgres (SYS-32).
//!
//! After every step that pushes to the branch, the description of the pull request is rebuilt:
//! its top section stays, then the run line, the commits and each handoff file in full
//! (`b42_bug::handoff::pr_body`). The newest handoff is kept in `features.handoff` for the
//! board's PRs pane (SYS-33).

//!
//! The questions of a handoff to the owner (SYS-141) are recorded with it, and the gate holds
//! the feature until they are answered and written (arc42 06 "Where the gate is").

use crate::shape::{FeatureLane, branch};
use crate::store::{self, Feature};
use anyhow::{Context, Result};
use b42_bug::handoff::{self, Work};
use b42_bug::ports::{RepoRef, Step};
use b42_bug::question;
use sqlx::PgExecutor;

/// The top section of the design pull request: what it is and where to answer.
/// ASSUMPTION: owner decision 3 (decision-first design PRs) has no code yet, so this is the
/// whole top section; when the decisions are written into the pull request they go here.
pub(crate) fn top(n: i32) -> String {
    format!(
        "Design for #{n}.\n\nDrafted by the Shape step (SYS-17). Answer at T1 in the \
         Inbox; reviews on this pull request are not read (ADR-0006).\n"
    )
}

impl FeatureLane {
    /// Keep `text` as the newest handoff of the feature.
    pub(crate) async fn keep_handoff<'e>(
        &self,
        db: impl PgExecutor<'e>,
        f: &Feature,
        step: Step,
        text: &str,
    ) -> Result<()> {
        sqlx::query("update features set handoff = $2, handoff_step = $3 where id = $1")
            .bind(f.id)
            .bind(text)
            .bind(step.as_str())
            .execute(db)
            .await
            .context("cannot save the handoff")?;
        Ok(())
    }

    /// Save the result of an accepted `step`, its handoff and the questions the handoff asks,
    /// all or nothing; then show a toast for each question.
    pub(crate) async fn save_step(
        &self,
        f: &Feature,
        step: Step,
        path: &str,
        text: &str,
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        self.keep_handoff(&mut *tx, f, step, text).await?;
        store::save(&mut *tx, f).await?;
        let items = question::record(
            &mut tx,
            &question::Work::Feature(f.id),
            step,
            Some(&branch(f.issue_number)),
            path,
            text,
        )
        .await?;
        tx.commit().await?;
        for item in items {
            // The item is saved: a failed toast must not fail the step.
            if let Err(e) = self.ports.inbox.toast(item).await {
                eprintln!("b42: toast of inbox item {item}: {e:#}");
            }
        }
        Ok(())
    }

    /// Ask the gate: whether a question holds the feature. The description of the pull request
    /// is rebuilt when the gate wrote answers.
    pub(crate) async fn held(&self, f: &Feature, repo: &RepoRef) -> Result<bool> {
        let work = question::Work::Feature(f.id);
        let gate = question::gate(&self.pool, &*self.ports.code, repo, &work).await?;
        if gate.wrote {
            // The run line stays the one of the newest step.
            let newest: Option<String> =
                sqlx::query_scalar("select handoff_step from features where id = $1")
                    .bind(f.id)
                    .fetch_one(&self.pool)
                    .await?;
            let step = [Step::Design, Step::Cut, Step::Rebase]
                .into_iter()
                .find(|s| newest.as_deref() == Some(s.as_str()))
                .unwrap_or(Step::Shape);
            self.refresh_brief(f, repo, &branch(f.issue_number), step)
                .await;
        }
        Ok(gate.held)
    }

    /// The owner's written answers as a file of a later step's context pack.
    pub(crate) async fn answers_file(&self, f: &Feature) -> Result<Option<(String, String)>> {
        let answers = question::answers(&self.pool, &question::Work::Feature(f.id)).await?;
        Ok(answers.map(|a| {
            (
                "18-owner-answers.md".to_owned(),
                format!("# Owner answers\n\n{a}\n"),
            )
        }))
    }

    /// The description of the design pull request after `step`.
    pub(crate) async fn brief_body(
        &self,
        f: &Feature,
        repo: &RepoRef,
        branch: &str,
        step: Step,
    ) -> Result<String> {
        let run = handoff::last_run(&self.pool, Work::Feature, f.id, step).await;
        handoff::build_body(
            &*self.ports.code,
            repo,
            branch,
            &handoff::dir(Work::Feature, f.issue_number),
            &top(f.issue_number),
            &handoff::run_line(step, run),
        )
        .await
    }

    /// Rebuild the description after `step` pushed; best effort (see `handoff::refresh`).
    pub(crate) async fn refresh_brief(
        &self,
        f: &Feature,
        repo: &RepoRef,
        branch: &str,
        step: Step,
    ) {
        let Some(pr) = f.pr_number else { return };
        let run = handoff::last_run(&self.pool, Work::Feature, f.id, step).await;
        handoff::refresh(
            &*self.ports.code,
            repo,
            pr,
            branch,
            &handoff::dir(Work::Feature, f.issue_number),
            &top(f.issue_number),
            &handoff::run_line(step, run),
        )
        .await;
    }
}
