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
    home_dir: PathBuf,
    /// `Shape demo F30`, read from the database on the first request.
    label: Option<String>,
    pending: Vec<Pending>,
}

impl<'a> PermissionWatch<'a> {
    pub fn new(agent: &'a dyn AgentCli, run_id: i64, home_dir: &Path) -> PermissionWatch<'a> {
        PermissionWatch {
            agent,
            run_id,
            home_dir: home_dir.to_owned(),
            label: None,
            pending: Vec::new(),
        }
    }

    async fn label(&mut self, pool: &PgPool) -> Result<String> {
        if let Some(l) = &self.label {
            return Ok(l.clone());
        }
        let row: Option<(String, Option<String>)> = sqlx::query_as(&format!(
            "select s.step, {reference} from step_runs s where s.id = $1",
            reference = b42_store::refs::of_run("s")
        ))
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

    /// A file of the request/answer directory, relative to the home (SYS-61).
    fn rel(name: String) -> PathBuf {
        Path::new(DIR_REL).join(name)
    }

    /// New request files; stems in file-name order. Only a regular file is a request.
    fn new_stems(&self) -> Vec<String> {
        let mut stems: Vec<String> = b42_confined::list(&self.home_dir, DIR_REL)
            .into_iter()
            .flatten()
            .filter(|(_, kind)| kind.is_file())
            .filter_map(|(name, _)| name.strip_suffix(".request.json").map(str::to_owned))
            .filter(|s| !self.pending.iter().any(|p| &p.stem == s))
            .collect();
        stems.sort();
        stems
    }

    /// One pass: raise items for new requests, hand answers to the hooks, close the items whose
    /// dialog was answered in the pane.
    pub async fn poll(&mut self, pool: &PgPool) -> Result<()> {
        for stem in self.new_stems() {
            let rel = Self::rel(format!("{stem}.request.json"));
            let text = b42_confined::read_to_string(&self.home_dir, rel).unwrap_or_default();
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
            let rel = Self::rel(format!("{}.request.json", p.stem));
            if b42_confined::open(&self.home_dir, rel).is_err() {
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
                    let by = store::answered_by(pool, p.item)
                        .await
                        .context("cannot read who answered the permission item")?;
                    let author = by.unconfirmed.then_some(by.words.as_str());
                    self.write_answer(&p.stem, &answer, note.as_deref(), author)?;
                    p.answered = true;
                }
            }
            still.push(p);
        }
        self.pending = still;
        Ok(())
    }

    /// The answer file, written whole and renamed so the hook never reads half of it. `author`
    /// is set unless the answer is the owner's; a deny message names it before the note.
    fn write_answer(
        &self,
        stem: &str,
        answer: &str,
        note: Option<&str>,
        author: Option<&str>,
    ) -> Result<()> {
        let verdict = if answer == "allow" { "allow" } else { "deny" };
        let note = note.map(str::trim).filter(|n| !n.is_empty());
        let message = match (author.filter(|_| verdict == "deny"), note) {
            (Some(a), Some(n)) => Some(format!("{a}: {n}")),
            (a, n) => a.or(n).map(str::to_owned),
        };
        let text = match message {
            Some(m) => format!("{verdict}\n{m}\n"),
            None => format!("{verdict}\n"),
        };
        let rel = Self::rel(format!("{stem}.answer"));
        b42_confined::write(&self.home_dir, rel, text.as_bytes())?;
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
