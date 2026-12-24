//! Permission prompts of an interactive run become inbox items (ADR-0010).
//!
//! An interactive run's hook (the adapter's script in the run's mounted home) writes each request
//! under `<home>/.b42/permission/<n>.request.json` and waits for `<n>.answer`; the runner watches
//! the directory, raises an inbox item per request and writes the answer file once the owner
//! answered. Nothing here ever answers `allow` by itself. The hook script and the reading of a
//! request belong to the adapter (`AgentCli::permission_prompt`).

use anyhow::{Context, Result};
use b42_agent::AgentCli;
use b42_inbox::store::{self, NewItem};
use sqlx::PgPool;
use std::path::{Path, PathBuf};

/// The request/answer directory, relative to the run's home.
pub const DIR_REL: &str = b42_agent::PERMISSION_DIR_REL;
/// The answer recorded when the dialog was answered in the run pane.
pub const IN_PANE: &str = "answered in pane";
/// The note of such an item.
pub const IN_PANE_NOTE: &str = "answered in the run pane";

struct Pending {
    stem: String,
    item: i64,
    /// An answer file was written; the hook removes the request file after it.
    answered: bool,
}

/// Watches one run's request directory.
pub struct PermissionWatch<'a> {
    agent: &'a dyn AgentCli,
    run_id: i64,
    dir: PathBuf,
    /// `Shape demo#30`, read from the database on the first request.
    label: Option<String>,
    pending: Vec<Pending>,
}

impl<'a> PermissionWatch<'a> {
    pub fn new(agent: &'a dyn AgentCli, run_id: i64, home_dir: &Path) -> PermissionWatch<'a> {
        PermissionWatch {
            agent,
            run_id,
            dir: home_dir.join(DIR_REL),
            label: None,
            pending: Vec::new(),
        }
    }

    async fn label(&mut self, pool: &PgPool) -> Result<String> {
        if let Some(l) = &self.label {
            return Ok(l.clone());
        }
        let row: Option<(String, Option<String>)> = sqlx::query_as(
            "select s.step, coalesce(rb.name || '#' || b.issue_number, \
                                     rf.name || '#' || f.issue_number) \
             from step_runs s \
             left join bugs b on b.id = s.bug_id \
             left join repos rb on rb.id = b.repo_id \
             left join features f on f.id = s.feature_id \
             left join repos rf on rf.id = f.repo_id \
             where s.id = $1",
        )
        .bind(self.run_id)
        .fetch_optional(pool)
        .await?;
        let label = match row {
            Some((step, reference)) => {
                let mut c = step.chars();
                let step = c
                    .next()
                    .map(|f| f.to_uppercase().chain(c).collect::<String>())
                    .unwrap_or_default();
                format!("{step} {}", reference.unwrap_or_default())
                    .trim()
                    .to_owned()
            }
            None => format!("run {}", self.run_id),
        };
        self.label = Some(label.clone());
        Ok(label)
    }

    fn request_path(&self, stem: &str) -> PathBuf {
        self.dir.join(format!("{stem}.request.json"))
    }

    /// New request files; stems in file-name order.
    fn new_stems(&self) -> Vec<String> {
        let mut stems: Vec<String> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                e.file_name()
                    .to_str()?
                    .strip_suffix(".request.json")
                    .map(str::to_owned)
            })
            .filter(|s| !self.pending.iter().any(|p| &p.stem == s))
            .collect();
        stems.sort();
        stems
    }

    /// One pass: raise items for new requests, hand answers to the hooks, close the items whose
    /// dialog was answered in the pane.
    pub async fn poll(&mut self, pool: &PgPool) -> Result<()> {
        for stem in self.new_stems() {
            let text = std::fs::read_to_string(self.request_path(&stem)).unwrap_or_default();
            let label = self.label(pool).await?;
            let prompt = self.agent.permission_prompt(&text);
            let item = NewItem {
                kind: "permission".into(),
                subject: format!("run {}", self.run_id),
                title: format!("{label} asks: {}", prompt.summary),
                body: format!(
                    "Run {} asks for permission to use {}.\n\n{}\n",
                    self.run_id, prompt.tool, prompt.detail,
                ),
                options: vec!["allow".into(), "deny".into()],
            };
            item.validate().map_err(anyhow::Error::msg)?;
            let id = store::add(pool, &item)
                .await
                .context("cannot raise the permission item")?;
            self.pending.push(Pending {
                stem,
                item: id,
                answered: false,
            });
        }
        let mut still = Vec::new();
        for mut p in std::mem::take(&mut self.pending) {
            if !self.request_path(&p.stem).exists() {
                if !p.answered {
                    close(pool, p.item, IN_PANE, IN_PANE_NOTE).await?;
                }
                continue;
            }
            if !p.answered {
                let row: Option<(Option<String>, Option<String>)> =
                    sqlx::query_as("select answer, note from inbox_items where id = $1")
                        .bind(p.item)
                        .fetch_optional(pool)
                        .await?;
                if let Some((Some(answer), note)) = row {
                    self.write_answer(&p.stem, &answer, note.as_deref())?;
                    p.answered = true;
                }
            }
            still.push(p);
        }
        self.pending = still;
        Ok(())
    }

    /// The answer file, written whole and renamed so the hook never reads half of it.
    fn write_answer(&self, stem: &str, answer: &str, note: Option<&str>) -> Result<()> {
        let verdict = if answer == "allow" { "allow" } else { "deny" };
        let text = match note.map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) => format!("{verdict}\n{n}\n"),
            None => format!("{verdict}\n"),
        };
        let tmp = self.dir.join(format!("{stem}.answer.tmp"));
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, self.dir.join(format!("{stem}.answer")))?;
        Ok(())
    }

    /// The run is over: its open items are moot.
    pub async fn finish(&mut self, pool: &PgPool) -> Result<()> {
        for p in std::mem::take(&mut self.pending) {
            if !p.answered {
                close(
                    pool,
                    p.item,
                    "run ended",
                    "the run ended before it was answered",
                )
                .await?;
            }
        }
        Ok(())
    }
}

/// Close an open item with an answer that is none of its options: the answer is appended to the
/// options (the table checks `answer in options`), so a closed item reads as what it was.
async fn close(pool: &PgPool, item: i64, answer: &str, note: &str) -> Result<()> {
    sqlx::query(
        "update inbox_items set options = options || $2::text, answer = $2, note = $3, \
         answered_at = now() where id = $1 and answer is null",
    )
    .bind(item)
    .bind(answer)
    .bind(note)
    .execute(pool)
    .await
    .context("cannot close the permission item")?;
    Ok(())
}
