//! Questions to the owner that a step marks in its handoff (SYS-141, arc42 08).

use crate::ports::Step;
use anyhow::{Context, Result};
use b42_inbox::store::{ANSWER, QUESTION, answered_by, cut_body};
use sqlx::{Postgres, Transaction};

/// What a list item of `## Next` starts with to be a question, in capitals.
const MARKER: &str = "QUESTION:";

/// The most characters of a question in an item's title; the body has it whole.
const TITLE_CHARS: usize = 200;

/// What a question of Build or Fix starts with when it asks for a test change (bug #366):
/// `TEST CHANGE: <path>:<line>: <what>`.
const TEST_CHANGE: &str = "TEST CHANGE:";

/// The test file a test change question names; `None` when the question is not one, or names
/// no `<path>:<line>`.
pub fn test_change_path(question: &str) -> Option<&str> {
    let (path, rest) = question.strip_prefix(TEST_CHANGE)?.split_once(':')?;
    let path = path.trim().trim_matches('`');
    let line = rest.trim_start().starts_with(|c: char| c.is_ascii_digit());
    (line && !path.is_empty() && !path.contains(char::is_whitespace)).then_some(path)
}

/// Whether a note starts with the word `yes`, in any case.
pub fn says_yes(note: &str) -> bool {
    let word = note
        .trim_start()
        .split(|c: char| !c.is_alphanumeric())
        .next();
    word.is_some_and(|w| w.eq_ignore_ascii_case("yes"))
}

/// The test changes of a work that the owner approved and no run has made yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestChange {
    pub items: Vec<i64>,
    /// The approved questions, as asked.
    pub questions: Vec<String>,
    /// The files they name: all a run may change.
    pub files: Vec<String>,
    /// Bug #393: the questions and answers of those Resolve asked; when there are any, Build
    /// runs after the change, with this as its input.
    pub then_build: Option<String>,
}

/// Bug #393: what the owner's yes to a Resolve question sends the story back for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendBack {
    /// The questions to record as acted on now; a test change is recorded when it is made.
    pub items: Vec<i64>,
    /// The approved questions with their answers: the next step's input.
    pub text: String,
}

/// Whether a question asks to send the story back: `back to Test` or `back to Build`, with or
/// without an article.
fn asks_back(question: &str) -> bool {
    let lower = question.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !matches!(*w, "a" | "an" | "the"))
        .collect();
    words
        .windows(3)
        .any(|w| w[0] == "back" && w[1] == "to" && matches!(w[2], "test" | "build"))
}

/// The Resolve questions of `work` that the owner approved with a yes, that send the story back
/// and that no step has acted on yet.
pub async fn resolve_send_back(pool: &sqlx::PgPool, work: &Work) -> Result<Option<SendBack>> {
    let (bug, feature, story, _) = key(work);
    let rows: Vec<Row> = sqlx::query_as(
        "select q.inbox_item_id as item, q.step, q.question, q.branch, q.path, i.answer, i.note \
         from questions q join inbox_items i on i.id = q.inbox_item_id \
         where q.applied_at is null and q.step = 'resolve' \
         and q.bug_id is not distinct from $1 and q.feature_id is not distinct from $2 \
         and q.story_id is not distinct from $3 order by q.inbox_item_id",
    )
    .bind(bug)
    .bind(feature)
    .bind(story)
    .fetch_all(pool)
    .await
    .context("cannot read the Resolve questions")?;
    let mut back = Vec::new();
    for r in rows {
        if (test_change_path(&r.question).is_some() || asks_back(&r.question))
            && r.approved(pool).await?
        {
            back.push(r);
        }
    }
    if back.is_empty() {
        return Ok(None);
    }
    Ok(Some(SendBack {
        items: back
            .iter()
            .filter(|r| test_change_path(&r.question).is_none())
            .map(|r| r.item)
            .collect(),
        text: sent_back_text(back.iter()),
    }))
}

fn sent_back_text<'a>(rows: impl Iterator<Item = &'a Row>) -> String {
    let blocks: Vec<String> = rows.map(block).collect();
    format!(
        "The owner sent the story back from Resolve.\n\n{}",
        blocks.join("\n\n")
    )
}

/// The test change questions of `work` that no run has made yet, asked by Build, Fix or
/// Resolve, each with whether the owner answered it and said yes. A yes of bureau42 counts only
/// once the owner kept its decision (bug #384).
async fn test_change_rows(pool: &sqlx::PgPool, work: &Work) -> Result<Vec<(Row, bool)>> {
    let (bug, feature, story, _) = key(work);
    let rows: Vec<Row> = sqlx::query_as(
        "select q.inbox_item_id as item, q.step, q.question, q.branch, q.path, i.answer, i.note \
         from questions q join inbox_items i on i.id = q.inbox_item_id \
         where q.applied_at is null and q.step in ('build', 'fix', 'resolve') \
         and q.bug_id is not distinct from $1 and q.feature_id is not distinct from $2 \
         and q.story_id is not distinct from $3 order by q.inbox_item_id",
    )
    .bind(bug)
    .bind(feature)
    .bind(story)
    .fetch_all(pool)
    .await
    .context("cannot read the test change questions")?;
    let mut changes = Vec::new();
    for r in rows {
        if test_change_path(&r.question).is_none() {
            continue;
        }
        let yes = r.approved(pool).await?;
        changes.push((r, yes));
    }
    Ok(changes)
}

/// The approved test changes of `work` that are still to be made.
pub async fn approved_test_change(pool: &sqlx::PgPool, work: &Work) -> Result<Option<TestChange>> {
    let rows: Vec<Row> = test_change_rows(pool, work)
        .await?
        .into_iter()
        .filter_map(|(r, yes)| yes.then_some(r))
        .collect();
    if rows.is_empty() {
        return Ok(None);
    }
    let mut files: Vec<String> = rows
        .iter()
        .filter_map(|r| test_change_path(&r.question))
        .map(str::to_owned)
        .collect();
    files.sort();
    files.dedup();
    let resolve: Vec<&Row> = rows.iter().filter(|r| r.step == "resolve").collect();
    let then_build = (!resolve.is_empty()).then(|| sent_back_text(resolve.into_iter()));
    Ok(Some(TestChange {
        then_build,
        items: rows.iter().map(|r| r.item).collect(),
        questions: rows.into_iter().map(|r| r.question).collect(),
        files,
    }))
}

/// Whether a test change of `work` waits for the owner's answer or, approved, for its run.
pub async fn test_change_pending(pool: &sqlx::PgPool, work: &Work) -> Result<bool> {
    let rows = test_change_rows(pool, work).await?;
    Ok(rows
        .iter()
        .any(|(r, yes)| *yes || r.answer.as_deref() != Some(ANSWER)))
}

/// Record that the test changes of `items` are made.
pub async fn test_change_applied(pool: &sqlx::PgPool, items: &[i64]) -> Result<()> {
    sqlx::query("update questions set applied_at = now() where inbox_item_id = any($1)")
        .bind(items)
        .execute(pool)
        .await
        .context("cannot record the test change")?;
    Ok(())
}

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
    for (line, fenced) in fenced_lines(text) {
        if !fenced && let Some((level @ 1..=2, title)) = heading(line.trim()) {
            inside = level == 2 && title.eq_ignore_ascii_case(name);
        } else if inside {
            lines.push((line.trim_end_matches(['\n', '\r']), fenced));
        }
    }
    lines
}

/// Every line with its line end, each with whether it belongs to a fenced block.
pub(crate) fn fenced_lines(text: &str) -> Vec<(&str, bool)> {
    // The character and length of the open fence.
    let mut fence: Option<(char, usize)> = None;
    text.split_inclusive('\n')
        .map(|line| {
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
            (line, fenced)
        })
        .collect()
}

fn opening_fence(line: &str) -> Option<(char, usize)> {
    let c = line.chars().next().filter(|&c| c == '`' || c == '~')?;
    let n = line.chars().take_while(|&x| x == c).count();
    // Backticks later in the line make it inline code, not a fence.
    (n >= 3 && !(c == '`' && line[n..].contains('`'))).then_some((c, n))
}

/// Level and title of a heading line.
pub(crate) fn heading(line: &str) -> Option<(usize, &str)> {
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
    let (bug, feature, story, accept) = key(work);
    let rows: Vec<Row> = sqlx::query_as(
        "select q.inbox_item_id as item, q.step, q.question, q.branch, q.path, i.answer, i.note \
         from questions q join inbox_items i on i.id = q.inbox_item_id \
         where q.settled_at is null and q.bug_id is not distinct from $1 \
         and q.feature_id is not distinct from $2 and q.story_id is not distinct from $3 \
         and (q.step = 'accept') = $4 order by q.inbox_item_id",
    )
    .bind(bug)
    .bind(feature)
    .bind(story)
    .bind(accept)
    .fetch_all(pool)
    .await
    .context("cannot read the questions")?;

    // The rows of each handoff, the oldest first.
    let mut handoffs: Vec<Vec<Row>> = Vec::new();
    for row in rows {
        match handoffs.iter_mut().find(|h| h[0].same_handoff(&row)) {
            Some(handoff) => handoff.push(row),
            None => handoffs.push(vec![row]),
        }
    }

    let mut gate = Gate {
        held: false,
        wrote: false,
    };
    for rows in &handoffs {
        if rows.iter().any(|r| r.answer.as_deref() != Some(ANSWER)) {
            gate.held = true;
            continue;
        }
        // A failure holds the work and does not hide what was written for other handoffs.
        match write(pool, code, repo, work, rows).await {
            Ok(()) => gate.wrote = true,
            Err(e) => {
                eprintln!("b42d: answers not written to {}: {e:#}", rows[0].path);
                gate.held = true;
            }
        }
    }
    Ok(gate)
}

/// The written questions and answers of `work`; for a story or an acceptance also those of
/// the feature itself.
pub async fn answers(pool: &sqlx::PgPool, work: &Work) -> Result<Option<String>> {
    let (bug, feature, story, accept) = key(work);
    let with_feature = matches!(work, Work::Story { .. } | Work::Acceptance(_));
    let rows: Vec<Row> = sqlx::query_as(
        "select q.inbox_item_id as item, q.step, q.question, q.branch, q.path, i.answer, i.note \
         from questions q join inbox_items i on i.id = q.inbox_item_id \
         where q.settled_at is not null and ((q.bug_id is not distinct from $1 \
         and q.feature_id is not distinct from $2 and q.story_id is not distinct from $3 \
         and (q.step = 'accept') = $4) \
         or ($5 and q.feature_id = $2 and q.story_id is null and q.step <> 'accept')) \
         order by q.inbox_item_id",
    )
    .bind(bug)
    .bind(feature)
    .bind(story)
    .bind(accept)
    .bind(with_feature)
    .fetch_all(pool)
    .await
    .context("cannot read the answers")?;
    let blocks: Vec<String> = rows.iter().map(block).collect();
    Ok((!blocks.is_empty()).then(|| blocks.join("\n\n")))
}

/// `bug_id`, `feature_id`, `story_id` of the rows of `work`, and whether they are Accept's.
fn key(work: &Work) -> (Option<i64>, Option<i64>, Option<&str>, bool) {
    match work {
        Work::Bug(id) => (Some(*id), None, None, false),
        Work::Feature(id) => (None, Some(*id), None, false),
        Work::Story { feature, story } => (None, Some(*feature), Some(story), false),
        Work::Acceptance(id) => (None, Some(*id), None, true),
    }
}

/// A question with its item.
#[derive(sqlx::FromRow)]
struct Row {
    item: i64,
    step: String,
    question: String,
    branch: Option<String>,
    path: String,
    answer: Option<String>,
    note: Option<String>,
}

impl Row {
    /// Whether the owner answered and said yes; a yes of bureau42 that the owner has not kept
    /// is not the owner's (bug #384).
    async fn approved(&self, pool: &sqlx::PgPool) -> Result<bool> {
        Ok(self.answer.as_deref() == Some(ANSWER)
            && self.note.as_deref().is_some_and(says_yes)
            && !answered_by(pool, self.item)
                .await
                .context("cannot read who answered a question")?
                .unconfirmed)
    }

    fn same_handoff(&self, other: &Row) -> bool {
        (&self.step, &self.branch, &self.path) == (&other.step, &other.branch, &other.path)
    }
}

/// Write the answers of one handoff to its file and stored copy, then settle its rows.
async fn write(
    pool: &sqlx::PgPool,
    code: &dyn crate::ports::CodeHost,
    repo: &crate::ports::RepoRef,
    work: &Work,
    rows: &[Row],
) -> Result<()> {
    let Row {
        step, branch, path, ..
    } = &rows[0];
    let file = match branch {
        Some(branch) => code
            .read_file(repo, branch, path)
            .await?
            .map(|read| (branch, read)),
        None => None,
    };
    let text = match file {
        Some((branch, read)) => {
            let text = with_answers(&read, rows);
            if text != read {
                let items: Vec<String> = rows.iter().map(|r| r.item.to_string()).collect();
                let message = format!("Owner answers: inbox item {}", items.join(", "));
                code.commit_file(repo, branch, path, &read, &text, &message)
                    .await?;
            }
            Some(text)
        }
        None => stored(pool, work, step)
            .await?
            .map(|copy| with_answers(&copy, rows)),
    };

    let mut transaction = pool.begin().await?;
    if let Some(text) = text {
        store(&mut transaction, work, step, &text).await?;
    }
    let items: Vec<i64> = rows.iter().map(|r| r.item).collect();
    sqlx::query("update questions set settled_at = now() where inbox_item_id = any($1)")
        .bind(items)
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    Ok(())
}

/// The stored copy of the handoff of `step`; `None` when the work holds another step's now.
async fn stored(pool: &sqlx::PgPool, work: &Work, step: &str) -> Result<Option<String>> {
    let sql = match work {
        Work::Bug(_) => {
            "select handoff from bugs where id = $1 and $2::text is null and handoff_step = $3"
        }
        Work::Feature(_) => {
            "select handoff from features where id = $1 and $2::text is null and handoff_step = $3"
        }
        Work::Story { .. } => {
            "select handoff from stories \
             where feature_id = $1 and story_id = $2 and handoff_step = $3"
        }
        // `accepts` has one step only.
        Work::Acceptance(_) => {
            "select handoff from accepts \
             where feature_id = $1 and $2::text is null and $3::text = 'accept'"
        }
    };
    let (bug, feature, story, _) = key(work);
    let copy: Option<Option<String>> = sqlx::query_scalar(sql)
        .bind(bug.or(feature))
        .bind(story)
        .bind(step)
        .fetch_optional(pool)
        .await
        .context("cannot read the stored handoff")?;
    Ok(copy.flatten())
}

/// Replace the stored copy, unless it is a newer step's.
async fn store(
    transaction: &mut Transaction<'_, Postgres>,
    work: &Work,
    step: &str,
    text: &str,
) -> Result<()> {
    let sql = match work {
        Work::Bug(_) => {
            "update bugs set handoff = $4 \
             where id = $1 and $2::text is null and handoff_step = $3"
        }
        Work::Feature(_) => {
            "update features set handoff = $4 \
             where id = $1 and $2::text is null and handoff_step = $3"
        }
        Work::Story { .. } => {
            "update stories set handoff = $4 \
             where feature_id = $1 and story_id = $2 and handoff_step = $3"
        }
        Work::Acceptance(_) => {
            "update accepts set handoff = $4 \
             where feature_id = $1 and $2::text is null and $3::text = 'accept'"
        }
    };
    let (bug, feature, story, _) = key(work);
    sqlx::query(sql)
        .bind(bug.or(feature))
        .bind(story)
        .bind(step)
        .bind(text)
        .execute(&mut **transaction)
        .await
        .context("cannot save the handoff")?;
    Ok(())
}

/// The line that names the item of a block; by it a written answer is found again.
fn item_line(item: i64) -> String {
    format!("Inbox item {item}:")
}

/// Question and note, unchanged, in a fence no run of backticks inside can close.
fn block(row: &Row) -> String {
    let note = row.note.as_deref().unwrap_or_default();
    let inside = format!("Question:\n{}\n\nAnswer:\n{note}", row.question);
    let longest = inside.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    format!("{}\n\n{fence}text\n{inside}\n{fence}", item_line(row.item))
}

/// `handoff` with a block under `## Owner answers` for each row it does not name yet; a lone
/// `none` there is replaced.
fn with_answers(handoff: &str, rows: &[Row]) -> String {
    let lines = fenced_lines(handoff);
    fn level<'a>(&(line, fenced): &(&'a str, bool)) -> Option<(usize, &'a str)> {
        heading(line.trim()).filter(|&(level, _)| !fenced && level <= 2)
    }
    let start = lines.iter().position(|line| {
        level(line).is_some_and(|(n, title)| n == 2 && title.eq_ignore_ascii_case("Owner answers"))
    });
    let (before, body, after) = match start {
        Some(start) => {
            let end = lines[start + 1..]
                .iter()
                .position(|line| level(line).is_some())
                .map_or(lines.len(), |i| start + 1 + i);
            (&lines[..=start], &lines[start + 1..end], &lines[end..])
        }
        None => (&lines[..], &lines[..0], &lines[..0]),
    };

    let blocks: Vec<String> = rows
        .iter()
        .filter(|row| {
            let name = item_line(row.item);
            !body
                .iter()
                .any(|&(line, fenced)| !fenced && line.trim() == name)
        })
        .map(block)
        .collect();
    if blocks.is_empty() {
        return handoff.to_owned();
    }

    let join = |lines: &[(&str, bool)]| lines.iter().map(|l| l.0).collect::<String>();
    let mut text = join(before);
    if start.is_none() {
        text = format!("{}\n\n## Owner answers\n", text.trim_end());
    } else if !text.ends_with('\n') {
        text.push('\n');
    }
    // MD022: a blank line below the heading.
    text.push('\n');
    let kept = join(body);
    let kept = kept.trim_start_matches(['\n', '\r']).trim_end();
    let lone = kept.trim().trim_start_matches(['-', '*']).trim();
    if !kept.is_empty() && !lone.trim_end_matches('.').eq_ignore_ascii_case("none") {
        text.push_str(kept);
        text.push_str("\n\n");
    }
    text.push_str(&blocks.join("\n\n"));
    text.push('\n');
    if !after.is_empty() {
        text.push('\n');
        text.push_str(&join(after));
    }
    text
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bug366_a_test_change_question_names_its_file() {
        for q in [
            "TEST CHANGE: tests/a.py:2: expect 0",
            "TEST CHANGE: `tests/a.py`:2: expect 0",
            "TEST CHANGE: `tests/a.py:2`: expect 0",
        ] {
            assert_eq!(test_change_path(q), Some("tests/a.py"), "{q}");
        }
        for q in [
            "Change `tests/a.py` line 2?",
            "TEST CHANGE: tests/a.py: expect 0",
            "TEST CHANGE: the test of a:2 is wrong",
        ] {
            assert_eq!(test_change_path(q), None, "{q}");
        }
    }

    #[test]
    fn bug393_a_question_that_asks_back_to_test_or_build_is_a_send_back() {
        for q in [
            "May this go back to Build to correct the writer?",
            "May the story go back to a Test step, then Build?",
            "Send it back to the `Test` step?",
        ] {
            assert!(asks_back(q), "{q}");
        }
        for q in [
            "Which side wins?",
            "Go back to testing the old way?",
            "Build it?",
        ] {
            assert!(!asks_back(q), "{q}");
        }
    }

    #[test]
    fn bug366_only_a_note_that_starts_with_yes_approves() {
        assert!(says_yes("yes") && says_yes(" Yes, change that line."));
        assert!(!says_yes("no") && !says_yes("Yesterday's answer stands") && !says_yes(""));
    }
}
