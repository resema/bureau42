//! Questions to the owner that a step marks in its handoff (SYS-141, arc42 08).

use crate::ports::Step;
use anyhow::{Context, Result};
use b42_inbox::store::{ANSWER, QUESTION, cut_body};
use sqlx::{Postgres, Transaction};

/// What a list item of `## Next` starts with to be a question, in capitals.
const MARKER: &str = "QUESTION:";

/// The most characters of a question in an item's title; the body has it whole.
const TITLE_CHARS: usize = 200;

/// The work that asked. The numbers are row ids of `bugs` and `features`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Work {
    Bug(i64),
    Feature(i64),
    Story { feature: i64, story: String },
    Acceptance(i64),
}

/// The marked questions of `## Next`, in order, without the marker.
pub fn parse(handoff: &str) -> Vec<String> {
    let mut questions = Vec::new();
    // The lines of the question being read.
    let mut open: Option<Vec<&str>> = None;
    let mut close = |open: &mut Option<Vec<&str>>| {
        if let Some(lines) = open.take() {
            let text = lines.join(" ").trim().to_owned();
            if !text.is_empty() {
                questions.push(text);
            }
        }
    };
    for (line, fenced) in section(handoff, "Next") {
        let line = line.trim();
        if fenced || line.is_empty() || heading(line).is_some() {
            close(&mut open);
        } else if let Some(item) = list_item(line) {
            close(&mut open);
            open = item.strip_prefix(MARKER).map(|rest| vec![rest.trim()]);
        } else if let Some(lines) = open.as_mut() {
            lines.push(line);
        }
    }
    close(&mut open);
    questions
}

/// The lines of the `## <name>` section, each with whether it belongs to a fenced block.
/// The section ends at the next heading of level 1 or 2 outside a fence.
fn section<'a>(text: &'a str, name: &str) -> Vec<(&'a str, bool)> {
    let mut lines = Vec::new();
    let mut inside = false;
    // The character and length of the open fence.
    let mut fence: Option<(char, usize)> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        let fenced = if let Some((c, n)) = fence {
            let run = trimmed.chars().take_while(|&x| x == c).count();
            if run >= n && run == trimmed.len() {
                fence = None;
            }
            true
        } else {
            fence = opening_fence(list_item(trimmed).unwrap_or(trimmed));
            fence.is_some()
        };
        if !fenced && let Some((level @ 1..=2, title)) = heading(trimmed) {
            inside = level == 2 && title.eq_ignore_ascii_case(name);
        } else if inside {
            lines.push((line, fenced));
        }
    }
    lines
}

fn opening_fence(line: &str) -> Option<(char, usize)> {
    let c = line.chars().next().filter(|&c| c == '`' || c == '~')?;
    let n = line.chars().take_while(|&x| x == c).count();
    // Backticks later in the line make it inline code, not a fence.
    (n >= 3 && !(c == '`' && line[n..].contains('`'))).then_some((c, n))
}

/// Level and title of a heading line.
fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.chars().take_while(|&c| c == '#').count();
    let rest = &line[level..];
    (level > 0 && (rest.is_empty() || rest.starts_with(char::is_whitespace)))
        .then(|| (level, rest.trim()))
}

/// The text of a list item line (`-`, `*` or a number with a dot).
fn list_item(line: &str) -> Option<&str> {
    let after_number = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let rest = if after_number.len() < line.len() {
        after_number.strip_prefix('.')?
    } else {
        line.strip_prefix(['-', '*'])?
    };
    rest.starts_with(char::is_whitespace)
        .then(|| rest.trim_start())
}

/// Insert one item and one row per question in the caller's transaction; returns the item ids
/// in the order of the questions.
pub async fn record(
    transaction: &mut Transaction<'_, Postgres>,
    work: &Work,
    step: Step,
    branch: Option<&str>,
    path: &str,
    handoff: &str,
) -> Result<Vec<i64>> {
    // ADR-0005: Shape asks nothing.
    if step == Step::Shape {
        return Ok(Vec::new());
    }
    let questions = parse(handoff);
    if questions.is_empty() {
        return Ok(Vec::new());
    }
    let asker = asker(transaction, work).await?;
    let step = step.as_str();
    let mut ids = Vec::new();
    for (seq, question) in (1i32..).zip(&questions) {
        let id: i64 = sqlx::query_scalar(
            "insert into inbox_items (kind, subject, title, body, options, repo_id) \
             values ($1, $2, $3, $4, $5, $6) returning id",
        )
        .bind(QUESTION)
        .bind(&asker.subject)
        .bind(title(question))
        .bind(cut_body(&body(question, step, &asker, handoff)))
        .bind(vec![ANSWER])
        .bind(asker.repo)
        .fetch_one(&mut **transaction)
        .await?;
        sqlx::query(
            "insert into questions (inbox_item_id, bug_id, feature_id, story_id, step, seq, \
             question, branch, path) values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(asker.bug)
        .bind(asker.feature)
        .bind(asker.story)
        .bind(step)
        .bind(seq)
        .bind(question)
        .bind(branch)
        .bind(path)
        .execute(&mut **transaction)
        .await?;
        ids.push(id);
    }
    Ok(ids)
}

/// What the item and the row say about the work that asked.
struct Asker<'a> {
    repo: i64,
    subject: String,
    title: String,
    bug: Option<i64>,
    feature: Option<i64>,
    story: Option<&'a str>,
}

async fn asker<'a>(
    transaction: &mut Transaction<'_, Postgres>,
    work: &'a Work,
) -> Result<Asker<'a>> {
    let (bug, feature, story) = match work {
        Work::Bug(id) => (Some(*id), None, None),
        Work::Feature(id) | Work::Acceptance(id) => (None, Some(*id), None),
        Work::Story { feature, story } => (None, Some(*feature), Some(story.as_str())),
    };
    let sql = if bug.is_some() {
        "select repo_id, issue_number, title from bugs where id = $1 and $2::text is null"
    } else {
        "select f.repo_id, f.issue_number, coalesce(t.title, f.title) from features f \
         left join stories t on t.feature_id = f.id and t.story_id = $2 where f.id = $1"
    };
    let (repo, number, title): (i64, i32, String) = sqlx::query_as(sql)
        .bind(bug.or(feature))
        .bind(story)
        .fetch_one(&mut **transaction)
        .await
        .with_context(|| format!("the work that asked: {work:?}"))?;
    let subject = match work {
        Work::Bug(_) => format!("bug #{number}"),
        Work::Feature(_) => format!("feature #{number}"),
        Work::Story { story, .. } => format!("feature #{number} story {story}"),
        Work::Acceptance(_) => format!("feature #{number} acceptance"),
    };
    Ok(Asker {
        repo,
        subject,
        title,
        bug,
        feature,
        story,
    })
}

fn title(question: &str) -> String {
    match question.char_indices().nth(TITLE_CHARS) {
        Some((end, _)) => format!("{}…", &question[..end]),
        None => question.to_owned(),
    }
}

/// What [`gate`] found and did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gate {
    /// A question of the work is open, or its answer is not yet written.
    pub held: bool,
    /// This call wrote answers, so a pull request description is out of date.
    pub wrote: bool,
}

/// Write the answered handoffs of `work`, then say whether it is held.
pub async fn gate(
    pool: &sqlx::PgPool,
    code: &dyn crate::ports::CodeHost,
    repo: &crate::ports::RepoRef,
    work: &Work,
) -> Result<Gate> {
    todo!()
}

/// The written questions and answers of `work`; for a story or an acceptance also those of
/// the feature itself.
pub async fn answers(pool: &sqlx::PgPool, work: &Work) -> Result<Option<String>> {
    todo!()
}

/// All the owner needs to answer (SYS-30). The question comes first, so a cut body keeps it.
fn body(question: &str, step: &str, asker: &Asker<'_>, handoff: &str) -> String {
    let text = |name| {
        let lines: Vec<&str> = section(handoff, name).iter().map(|l| l.0).collect();
        lines.join("\n").trim().to_owned()
    };
    format!(
        "Question:\n{question}\n\n\
         Asked by the {step} step of {subject}: {title}\n\n\
         Answer with `{ANSWER}` and a note; the note is your answer. The work waits until \
         every question of this step is answered. Your answers are then written into the \
         step's handoff and given to the later steps.\n\n\
         State, as the step left it:\n{state}\n\n\
         Next, as the step left it:\n{next}\n",
        subject = asker.subject,
        title = asker.title,
        state = text("State"),
        next = text("Next"),
    )
}
