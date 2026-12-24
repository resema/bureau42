//! The brief on a feature's design pull request and the newest handoff in Postgres (SYS-32).
//!
//! After every step that pushes to the branch, the description of the pull request is rebuilt:
//! its top section stays, then the run line, the commits and each handoff file in full
//! (`b42_bug::handoff::pr_body`). The newest handoff is kept in `features.handoff` for the
//! board's PRs pane (SYS-33).

use crate::shape::FeatureLane;
use crate::store::Feature;
use anyhow::{Context, Result};
use b42_bug::handoff::{self, Work};
use b42_bug::ports::{RepoRef, Step};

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
    pub(crate) async fn keep_handoff(&self, f: &Feature, step: Step, text: &str) -> Result<()> {
        sqlx::query("update features set handoff = $2, handoff_step = $3 where id = $1")
            .bind(f.id)
            .bind(text)
            .bind(step.as_str())
            .execute(&self.pool)
            .await
            .context("cannot save the handoff")?;
        Ok(())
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
