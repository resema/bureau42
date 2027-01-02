//! One pass of auto mode (F179 story `pass`).

use crate::classify::{Case, Class, Classified, Thing, classify_linked};
use crate::rules::{self, Changes};
use crate::switch;
use anyhow::{Result, anyhow, bail};
use b42_inbox::store::{self, ANSWER, Item, SEND_BACK};
use b42_store::hold;
use serde_json::{Map, Value};
use sqlx::{PgConnection, PgExecutor, PgPool, Postgres, Transaction};
use std::future::Future;

/// What the deciding run is given to judge.
#[derive(Debug, Clone)]
pub struct Request {
    pub item: Item,
    pub classified: Classified,
    /// `None` when the case has no diff.
    pub diff: Option<Diff>,
}

/// What a pull request, or a deploy, changes.
#[derive(Debug, Clone)]
pub struct Diff {
    /// What the rules judge.
    pub changes: Changes,
    /// The diff as text, as the run reads it.
    pub text: String,
    /// Every changed path with its blob at the head, `None` for a removed path (the old name
    /// of a rename too), as `b42_inbox::diff_fingerprint` takes them.
    pub blobs: Vec<(String, Option<String>)>,
}

/// The pull request an item is about.
#[derive(Debug, Clone)]
pub struct Pull {
    pub head: String,
    /// It is in bureau42's own repository.
    pub own_repository: bool,
    /// Against the default branch.
    pub diff: Diff,
}

/// How a deciding run ended. Any other failure is an `Err`.
#[derive(Debug, Clone)]
pub enum Outcome {
    /// The content of `.b42/decide.json`, and the run in `step_runs`.
    Proposal { text: String, run: Option<i64> },
    /// The usage guard or the usage limit refused the run.
    Refused(String),
}

/// The deciding agent.
pub trait Decider: Send + Sync {
    fn decide(&self, request: &Request) -> impl Future<Output = Result<Outcome>> + Send;
}

/// GitHub's files and diffs.
pub trait GitHub: Send + Sync {
    /// The pull request that the item is about.
    fn pull(&self, item: i64, thing: &Thing) -> impl Future<Output = Result<Pull>> + Send;
    /// The head of that pull request now.
    fn head(&self, item: i64, thing: &Thing) -> impl Future<Output = Result<String>> + Send;
    /// The head of the thing's own branch now, with or without a pull request; `None` when it
    /// has no branch. By default the head of its pull request.
    fn branch_head(
        &self,
        item: i64,
        thing: &Thing,
    ) -> impl Future<Output = Result<Option<String>>> + Send {
        async move { self.head(item, thing).await.map(Some) }
    }
    /// What `head` changes since `base` in bureau42's own repository.
    fn compare(&self, base: &str, head: &str) -> impl Future<Output = Result<Diff>> + Send;
}

/// The build that runs now.
pub trait RunningBuild: Send + Sync {
    /// Its commit; `None` when it is not known.
    fn running(&self) -> Option<String>;
}

/// The most characters of a diff that a run can rate.
const MAX_DIFF: usize = 400_000;

/// The most characters of each text of the agent that is kept (`ASSUMPTION`).
const MAX_TEXT: usize = 4000;

/// One pass of auto mode (arc42 06).
pub async fn pass<A: Decider, G: GitHub, B: RunningBuild>(
    db: &PgPool,
    agent: &A,
    github: &G,
    build: &B,
) -> Result<()> {
    if !switch::is_on(db).await? || hold::held(db).await?.is_some() {
        return Ok(());
    }
    let Some(period) = switch::state(db).await?.map(|s| s.period) else {
        return Ok(());
    };
    let left: Vec<i64> = sqlx::query_scalar("select item_id from auto_left where period = $1")
        .bind(period)
        .fetch_all(db)
        .await?;
    let mut open = store::list(db, false).await?;
    open.retain(|item| !left.contains(&item.id));
    open.sort_by_key(|item| item.id);

    // An undo must not consume one of the three slots on every pass.
    let mut ready = Vec::new();
    for item in open {
        let class = classify_linked(db, item.id).await;
        if let Ok(Class::Case(c)) = &class
            && crate::undo::open(db, &c.thing).await?.is_some()
        {
            continue;
        }
        ready.push((item, class));
        if ready.len() == 3 {
            break;
        }
    }
    let mut open = ready.into_iter();
    let take = |item: Option<(Item, Result<Class>)>| async move {
        match item {
            Some(item) => take_item(db, agent, github, build, period, item).await,
            None => Ok(()),
        }
    };
    // Up to three runs side by side.
    let (first, second, third) =
        tokio::join!(take(open.next()), take(open.next()), take(open.next()));
    first.and(second).and(third)
}

/// What an item is judged for.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Purpose {
    /// The pass, which writes the answer in this period.
    Pass { period: i64 },
    /// The replay, which writes nothing: what only guards a write is left out (an undone
    /// decision, the once-only limits of a period, the head of the branch), and a marked
    /// question, which stands in no file, is judged too.
    Replay,
}

/// What one pass does with one item.
pub(crate) enum Verdict {
    Answer(Box<Decision>),
    /// Left to the owner, and why.
    Left(String),
    /// Not judged, and why: nothing is written, so a later pass takes the item again.
    Later(String),
}

/// An answer that passed the gate, and its record.
pub(crate) struct Decision {
    pub(crate) case: Case,
    pub(crate) thing: String,
    pub(crate) asked: String,
    pub(crate) answer: String,
    pub(crate) note: Option<String>,
    pub(crate) why: String,
    pub(crate) undo: String,
    pub(crate) critical: bool,
    /// The judged head. For a `retry` no diff is judged: it is the head of the branch before
    /// the rerun, where an undo puts the branch back to (SYS-98).
    pub(crate) head: Option<String>,
    pub(crate) fingerprint: Option<String>,
    pub(crate) run: Option<i64>,
}

async fn take_item<A: Decider, G: GitHub, B: RunningBuild>(
    db: &PgPool,
    agent: &A,
    github: &G,
    build: &B,
    period: i64,
    (item, class): (Item, Result<Class>),
) -> Result<()> {
    let id = item.id;
    let purpose = Purpose::Pass { period };
    let verdict = judge(db, agent, github, build, purpose, item, class)
        .await
        .unwrap_or_else(|e| Verdict::Left(format!("{e:#}")));
    match verdict {
        Verdict::Answer(decision) => match write(db, id, period, &decision).await {
            Ok(()) => Ok(()),
            Err(e) => leave(db, id, period, &format!("{e:#}")).await,
        },
        Verdict::Left(why) => leave(db, id, period, &why).await,
        Verdict::Later(_) => Ok(()),
    }
}

/// The judging of one item, which writes nothing: take its class, apply what needs no agent,
/// run the agent and gate its proposal.
pub(crate) async fn judge<A: Decider, G: GitHub, B: RunningBuild>(
    db: &PgPool,
    agent: &A,
    github: &G,
    build: &B,
    purpose: Purpose,
    item: Item,
    class: Result<Class>,
) -> Result<Verdict> {
    let classified = match class? {
        Class::Case(classified) => classified,
        Class::Waits(why) => return Ok(Verdict::Left(why)),
    };
    let case = classified.case;
    let thing = thing_text(&classified.thing);
    if let Purpose::Pass { period } = purpose {
        if crate::undo::undone(db, &thing).await? {
            return Ok(Verdict::Left(UNDONE.to_owned()));
        }
        if let Some(why) = used_up(db, period, case, &thing).await? {
            return Ok(Verdict::Left(why.to_owned()));
        }
    }

    let mut own_repository = true;
    let mut head = None;
    let mut before = None;
    let diff = match (case, &classified.thing) {
        (Case::Intent | Case::Cut | Case::ProtectedPath, about) => {
            let pull = github.pull(item.id, about).await?;
            own_repository = pull.own_repository;
            head = Some(pull.head);
            Some(pull.diff)
        }
        (Case::Deploy, Thing::Deploy(offered)) => {
            let Some(running) = build.running() else {
                return Ok(Verdict::Left("the running build is not known".into()));
            };
            let diff = github.compare(&running, offered).await?;
            head = Some(offered.clone());
            before = Some(running);
            Some(diff)
        }
        _ => None,
    };

    let ruled = match (case, &classified.thing) {
        (Case::Intent, _) => Some(rules::Case::Intent),
        (Case::Cut, _) => Some(rules::Case::Cut),
        (Case::OpenQuestion, Thing::Question { path, .. }) => {
            Some(rules::Case::Question { file: path.clone() })
        }
        (Case::ProtectedPath, _) => Some(rules::Case::ProtectedPath),
        (Case::Deploy, _) => Some(rules::Case::Deploy),
        (Case::Retry, _) => Some(rules::Case::Retry),
        (Case::Permission, _) => Some(rules::Case::Permission),
        // A marked question: no file that its answer changes, so no rule over files.
        (Case::OpenQuestion, _) => match purpose {
            Purpose::Pass { .. } => bail!("an open question without its file"),
            Purpose::Replay => None,
        },
    };
    if let Some(ruled) = ruled {
        let held = rules::holds(&ruled, own_repository, diff.as_ref().map(|d| &d.changes));
        if !held.is_empty() {
            return Ok(Verdict::Left(format!("the rules leave it: {held:?}")));
        }
    }
    // More than MAX_DIFF characters: there is one at that index.
    if diff
        .as_ref()
        .is_some_and(|d| d.text.chars().nth(MAX_DIFF).is_some())
    {
        return Ok(Verdict::Left("the diff is too large to be rated".into()));
    }

    let fingerprint = diff.as_ref().map(|d| {
        let blobs: Vec<(&str, Option<&str>)> = d
            .blobs
            .iter()
            .map(|(path, blob)| (path.as_str(), blob.as_deref()))
            .collect();
        b42_inbox::diff_fingerprint(&blobs)
    });
    let request = Request {
        item,
        classified,
        diff,
    };
    let (text, run) = match agent.decide(&request).await? {
        Outcome::Proposal { text, run } => (text, run),
        Outcome::Refused(why) => {
            return Ok(Verdict::Later(format!("the run was refused: {why}")));
        }
    };
    let proposal = match gate(&request.classified, &text) {
        Ok(proposal) => proposal,
        Err(why) => return Ok(Verdict::Left(why)),
    };

    let writes = matches!(purpose, Purpose::Pass { .. });
    if writes
        && let (Case::Intent | Case::Cut, Some(judged)) = (case, &head)
        && github
            .head(request.item.id, &request.classified.thing)
            .await?
            != *judged
    {
        return Ok(Verdict::Later("the head moved during the run".into()));
    }
    // Undo of a retry (SYS-98): the rerun moves the branch, so its head is read before the
    // answer is written.
    if writes && case == Case::Retry {
        head = github
            .branch_head(request.item.id, &request.classified.thing)
            .await?;
    }

    let added = added_to_undo(case, &proposal.answer, before.as_deref());
    Ok(Verdict::Answer(Box::new(Decision {
        case,
        thing,
        asked: format!("{}\n\n{}", request.item.title, request.item.body),
        critical: proposal.doubtful || !matches!(case, Case::Retry | Case::Permission),
        undo: format!("{}\nbureau42: {added}", proposal.undo),
        answer: proposal.answer,
        note: proposal.note,
        why: proposal.why,
        head,
        fingerprint,
        run,
    })))
}

/// A proposal that may be written.
struct Proposal {
    answer: String,
    /// Only with `send back`, `deny` and the `answer` of a free-text question.
    note: Option<String>,
    why: String,
    undo: String,
    /// Reported as unsure or not fully undoable.
    doubtful: bool,
}

/// The fields of arc42 05 "Interfaces"; a missing or unknown value counts as the unsafe one.
fn gate(classified: &Classified, text: &str) -> Result<Proposal, String> {
    let fields: Map<String, Value> =
        serde_json::from_str(text).map_err(|e| format!("the proposal cannot be read: {e}"))?;
    let field = |name: &str| fields.get(name).and_then(Value::as_str);
    let words = |name: &str| field(name).map(clean).filter(|t| !t.is_empty());
    let case = classified.case;

    let answer = field("answer").ok_or("the proposal has no answer")?;
    let allowed = match case {
        Case::Intent | Case::Cut | Case::ProtectedPath => ["approve", SEND_BACK].contains(&answer),
        Case::Deploy => answer == "approve",
        Case::Retry => answer == "retry",
        Case::Permission => answer == "deny",
        Case::OpenQuestion => answer != "cannot",
    };
    if !allowed || !classified.options.iter().any(|o| o == answer) {
        return Err(format!(
            "auto mode does not give the answer `{answer:.100}`"
        ));
    }
    if matches!(case, Case::Deploy | Case::ProtectedPath) && field("data_loss") != Some("none") {
        return Err("data loss is not ruled out".into());
    }
    if matches!(
        case,
        Case::Intent | Case::Cut | Case::ProtectedPath | Case::OpenQuestion
    ) && field("changes_adr_or_str") != Some("no")
    {
        return Err("a change of an ADR or StR is not ruled out".into());
    }
    // `answer` is the option of a free-text question: its note is the answer.
    let note = if [SEND_BACK, "deny", ANSWER].contains(&answer) {
        Some(words("note").ok_or_else(|| format!("`{answer}` has no note"))?)
    } else {
        None
    };
    Ok(Proposal {
        answer: answer.to_owned(),
        note,
        why: words("why").ok_or("the proposal does not say why")?,
        undo: words("undo").ok_or("the proposal does not say how to undo it")?,
        doubtful: field("unsure") != Some("no") || field("not_undoable") != Some("no"),
    })
}

/// Without control characters other than newline and tab, and cut to `MAX_TEXT` characters.
fn clean(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|&c| !c.is_control() || c == '\n' || c == '\t')
        .take(MAX_TEXT)
        .collect();
    kept.trim().to_owned()
}

/// What bureau42 itself will do on `undo`.
fn added_to_undo(case: Case, answer: &str, before: Option<&str>) -> String {
    match case {
        Case::Deploy => format!(
            "no roll back of the deploy, and a migration that has run stays. The build that ran \
             before is {}.",
            before.unwrap_or("not known")
        ),
        Case::Permission => "nothing to undo for a `deny`.".into(),
        Case::Retry => "stop a run that is still going; usage spent stays spent.".into(),
        _ if answer == SEND_BACK => "stop the redo and ask you again.".into(),
        _ => "stop work not merged, revert what was merged because of this in one pull request \
              and ask you again."
            .into(),
    }
}

/// `item_case` of a record.
pub(crate) fn case_text(case: Case) -> &'static str {
    match case {
        Case::Intent => "intent",
        Case::Cut => "cut",
        Case::OpenQuestion => "question",
        Case::ProtectedPath => "protected-path",
        Case::Deploy => "deploy",
        Case::Retry => "retry",
        Case::Permission => "permission",
    }
}

/// `thing` of a record.
pub(crate) fn thing_text(thing: &Thing) -> String {
    match thing {
        Thing::Bug(id) => format!("bug {id}"),
        Thing::Feature(id) => format!("feature {id}"),
        Thing::Story { feature, story } => format!("story {feature}/{story}"),
        Thing::Acceptance(id) => format!("acceptance {id}"),
        Thing::Question {
            repo,
            pr,
            path,
            q_id,
        } => format!("question {repo}#{pr} {path} {q_id}"),
        Thing::Deploy(sha) => format!("deploy {sha}"),
        Thing::Run(id) => format!("run {id}"),
    }
}

/// Why an item about a thing with an undone decision is left.
const UNDONE: &str = "the owner undid a decision on it";

/// Why the once-only limits of this period leave the item: one retry of a thing, one send back
/// of a step (the case of a thing).
async fn used_up<'e>(
    db: impl PgExecutor<'e>,
    period: i64,
    case: Case,
    thing: &str,
) -> Result<Option<&'static str>> {
    let (answer, why) = match case {
        Case::Retry => ("retry", "it was retried once already"),
        Case::Intent | Case::Cut | Case::ProtectedPath => {
            (SEND_BACK, "this step was sent back once already")
        }
        _ => return Ok(None),
    };
    let used: bool = sqlx::query_scalar(
        "select exists (select 1 from auto_decisions
         where period = $1 and item_case = $2 and thing = $3 and answer = $4)",
    )
    .bind(period)
    .bind(case_text(case))
    .bind(thing)
    .bind(answer)
    .fetch_one(db)
    .await?;
    Ok(used.then_some(why))
}

/// A transaction in which the pass may write about `item`: auto mode is still on in the same
/// period, no deploy holds and the item is open. `None` otherwise.
async fn writable(
    db: &PgPool,
    item: i64,
    period: i64,
) -> Result<Option<Transaction<'static, Postgres>>> {
    let mut tx = db.begin().await?;
    hold::lock(&mut tx).await?;
    // Holds back `off` until the end, and lets only one of the runs write at a time.
    sqlx::query("select 1 from auto_mode for update")
        .execute(&mut *tx)
        .await?;
    let same_period = switch::state(&mut *tx)
        .await?
        .is_some_and(|s| s.period == period);
    if !same_period || !switch::is_on(&mut *tx).await? || hold::held(&mut *tx).await?.is_some() {
        return Ok(None);
    }
    let open: Option<bool> =
        sqlx::query_scalar("select answer is null from inbox_items where id = $1 for update")
            .bind(item)
            .fetch_optional(&mut *tx)
            .await?;
    Ok((open == Some(true)).then_some(tx))
}

/// Mark the item as left to the owner for this period.
async fn leave(db: &PgPool, item: i64, period: i64, why: &str) -> Result<()> {
    if let Some(mut tx) = writable(db, item, period).await? {
        insert_left(&mut tx, item, period, why).await?;
        tx.commit().await?;
    }
    Ok(())
}

async fn insert_left(tx: &mut PgConnection, item: i64, period: i64, why: &str) -> Result<()> {
    sqlx::query(
        "insert into auto_left (item_id, period, why) values ($1, $2, $3)
         on conflict do nothing",
    )
    .bind(item)
    .bind(period)
    .bind(clean(why))
    .execute(tx)
    .await?;
    Ok(())
}

/// The answer and its record, in one transaction.
async fn write(db: &PgPool, item: i64, period: i64, decision: &Decision) -> Result<()> {
    let Some(mut tx) = writable(db, item, period).await? else {
        return Ok(());
    };
    if crate::undo::open_for(&mut *tx, &decision.thing)
        .await?
        .is_some()
    {
        return Ok(());
    }
    // Again: an undo may have been requested and carried out during the run.
    if crate::undo::undone(&mut *tx, &decision.thing).await? {
        insert_left(&mut tx, item, period, UNDONE).await?;
        tx.commit().await?;
        return Ok(());
    }
    // Again: a run beside this one may have used the limit up.
    if let Some(why) = used_up(&mut *tx, period, decision.case, &decision.thing).await? {
        insert_left(&mut tx, item, period, why).await?;
        tx.commit().await?;
        return Ok(());
    }
    store::answer_as_bureau42(&mut tx, item, &decision.answer, decision.note.as_deref())
        .await
        .map_err(|e| anyhow!("cannot answer item {item}: {e:?}"))?;
    sqlx::query(
        "insert into auto_decisions (period, item_id, item_case, thing, asked, answer, note,
             why, undo, critical, head, fingerprint, run_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(period)
    .bind(item)
    .bind(case_text(decision.case))
    .bind(&decision.thing)
    .bind(&decision.asked)
    .bind(&decision.answer)
    .bind(&decision.note)
    .bind(&decision.why)
    .bind(&decision.undo)
    .bind(decision.critical)
    .bind(&decision.head)
    .bind(&decision.fingerprint)
    .bind(decision.run)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
