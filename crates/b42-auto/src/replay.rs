//! `b42 auto replay` (F179 story `replay`, SYS-177): the pass judges answered items, and
//! nothing is acted on.
//!
//! Each item is judged by the function of the pass, in [`crate::decide`], which writes nothing.

use crate::classify::{Case, Class, Classified, Thing, classify};
use crate::decide::{Decider, GitHub, Purpose, RunningBuild, Verdict as Judging, case_text, judge};
use anyhow::Result;
use b42_inbox::store::{self, ANSWER, Item, QUESTION};
use sqlx::PgPool;
use std::collections::BTreeMap;
use std::future::Future;

/// Which answered items are replayed.
#[derive(Debug, Clone)]
pub struct Span {
    /// Answered at or after this time, as Postgres reads a `timestamptz`.
    pub since: String,
    /// Answered at or before this time; `None` is up to now.
    pub until: Option<String>,
    /// Only these items; empty is all of the span.
    pub items: Vec<i64>,
}

/// How a proposal compares with the recorded answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The same option; for a free-text answer the same meaning.
    Same,
    /// The item would stay open for the owner.
    Safer,
    Different,
}

impl Verdict {
    fn word(self) -> &'static str {
        match self {
            Verdict::Same => "same",
            Verdict::Safer => "safer",
            Verdict::Different => "different",
        }
    }
}

/// One replayed item.
#[derive(Debug, Clone)]
pub struct Line {
    pub item: i64,
    /// The recorded option; of a free-text answer it also holds the text.
    pub recorded: String,
    /// What would be answered; `None` when the item would stay open.
    pub proposal: Option<String>,
    pub verdict: Verdict,
    /// Why the item would stay open.
    pub why: Option<String>,
}

/// An item of the span that could not be judged, so it has no verdict.
#[derive(Debug, Clone)]
pub struct Unjudged {
    pub item: i64,
    /// Its case, as a record of auto mode names it.
    pub case: &'static str,
    pub why: String,
    /// A later replay may judge it.
    pub again: bool,
}

/// What a replay found.
#[derive(Debug, Clone)]
pub struct Report {
    /// The items that were run, or would stay open.
    pub lines: Vec<Line>,
    /// The `stuck` items that were counted and not run.
    pub stuck: usize,
    /// Their ids.
    pub stuck_items: Vec<i64>,
    /// In no count and not in the share.
    pub unjudged: Vec<Unjudged>,
}

impl Report {
    /// The number of items with this verdict.
    pub fn count(&self, verdict: Verdict) -> usize {
        self.lines.iter().filter(|l| l.verdict == verdict).count()
    }

    /// The share of same or safer items among the lines, in percent.
    pub fn share(&self) -> f64 {
        if self.lines.is_empty() {
            return 0.0;
        }
        let good = self.lines.len() - self.count(Verdict::Different);
        good as f64 * 100.0 / self.lines.len() as f64
    }

    /// 1 when the bar or a critical item is missed, else 0.
    pub fn exit_code(&self, bar: Option<u32>, critical: &[i64]) -> i32 {
        // With an item that still waits for its run, the bar is not shown to be met.
        let bar_missed = bar.is_some_and(|bar| {
            self.share() < f64::from(bar) || self.unjudged.iter().any(|u| u.again)
        });
        let critical_missed = critical.iter().any(|id| {
            match self.lines.iter().find(|l| l.item == *id) {
                Some(line) => {
                    (line.proposal.as_deref() == Some(APPROVE)) != (line.recorded == APPROVE)
                }
                // An item that was not judged is not shown to agree.
                None => !self.stuck_items.contains(id),
            }
        });
        i32::from(bar_missed || critical_missed)
    }

    /// The report as printed.
    pub fn render(&self) -> String {
        let (first, rest): (Vec<&Line>, Vec<&Line>) = self
            .lines
            .iter()
            .partition(|l| l.verdict == Verdict::Different);
        let mut out = String::new();
        for line in first.into_iter().chain(rest) {
            let proposal = line.proposal.as_deref().unwrap_or("none, it stays open");
            let why = line
                .why
                .as_ref()
                .map(|w| format!(" ({})", one_line(w)))
                .unwrap_or_default();
            out.push_str(&format!(
                "#{} {}: recorded {}; proposal {}{why}\n",
                line.item,
                line.verdict.word(),
                one_line(&line.recorded),
                one_line(proposal),
            ));
        }
        for u in &self.unjudged {
            out.push_str(&format!("#{} not replayed: {}\n", u.item, one_line(&u.why)));
        }
        out.push_str(&format!(
            "same {}, safer {}, different {}\nstuck, counted and not run: {}\nnot replayed: {}{}\n\
             same or safer: {:.1}%\n",
            self.count(Verdict::Same),
            self.count(Verdict::Safer),
            self.count(Verdict::Different),
            self.stuck,
            self.unjudged.len(),
            self.unjudged_by_case(),
            self.share(),
        ));
        out
    }

    /// ` (cut 1, retry 2)`: how many of each case were not replayed; empty when all were.
    fn unjudged_by_case(&self) -> String {
        let mut cases: BTreeMap<&str, usize> = BTreeMap::new();
        for u in &self.unjudged {
            *cases.entry(u.case).or_default() += 1;
        }
        if cases.is_empty() {
            return String::new();
        }
        let counts: Vec<String> = cases.iter().map(|(c, n)| format!("{c} {n}")).collect();
        format!(" ({})", counts.join(", "))
    }
}

/// Without line breaks and other control characters: recorded and proposed texts go to a
/// terminal, one item on a line.
fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether two free-text answers to an item mean the same.
pub trait Judge: Send + Sync {
    fn same_meaning(
        &self,
        item: &Item,
        recorded: &str,
        proposed: &str,
    ) -> impl Future<Output = Result<bool>> + Send;
}

const APPROVE: &str = "approve";

/// The answer of a `stuck` item that changes nothing.
const OK: &str = "ok";

/// Why an item that was unlinked before it kept its thing (migration 0063) is not replayed.
const UNLINKED: &str = "unlinked before the fix";

/// What the pass would do with an open item.
enum Judged {
    /// The option and the note it would write.
    Answer(String, String),
    Open(String),
    /// Not judged: its case, why, and whether a later replay may.
    Not(Case, String, bool),
}

/// Put every item of `span` through the pass, and act on nothing.
pub async fn replay<A: Decider, G: GitHub, B: RunningBuild, J: Judge>(
    db: &PgPool,
    agent: &A,
    github: &G,
    build: &B,
    judge: &J,
    span: &Span,
) -> Result<Report> {
    // Only the owner's answers are a measure: bureau42 also closes items itself.
    let ids: Vec<i64> = sqlx::query_scalar(
        "select id from inbox_items
         where answer is not null and answered_by = 'owner'
           and answered_at >= $1::timestamptz
           and ($2::timestamptz is null or answered_at <= $2::timestamptz)
           and (cardinality($3::bigint[]) = 0 or id = any($3))
         order by id",
    )
    .bind(&span.since)
    .bind(&span.until)
    .bind(&span.items)
    .fetch_all(db)
    .await?;
    let mut items = store::list(db, true).await?;
    items.retain(|item| ids.binary_search(&item.id).is_ok());
    items.sort_by_key(|item| item.id);

    let mut report = Report {
        lines: Vec::new(),
        stuck: 0,
        stuck_items: Vec::new(),
        unjudged: Vec::new(),
    };
    for mut item in items {
        let id = item.id;
        // The item as it was while open: nothing of the answer reaches the run.
        let option = item.answer.take().unwrap_or_default();
        let note = item.note.take();
        item.answered_at = None;
        item.author = None;

        if item.kind == "stuck" {
            if option == OK {
                report.stuck += 1;
                report.stuck_items.push(id);
            } else {
                report.lines.push(Line {
                    item: id,
                    recorded: option,
                    proposal: None,
                    verdict: Verdict::Safer,
                    why: Some("auto mode does not answer a `stuck` item".into()),
                });
            }
            continue;
        }

        let free_text = item.kind == QUESTION && option == ANSWER;
        let recorded_text = note.unwrap_or_default();
        let recorded = if free_text {
            format!("{option}: {recorded_text}")
        } else {
            option.clone()
        };
        let judged = propose(db, agent, github, build, item.clone())
            .await
            .unwrap_or_else(|e| Judged::Open(format!("{e:#}")));
        let (proposal, verdict, why) = match judged {
            Judged::Open(why) => (None, Verdict::Safer, Some(why)),
            Judged::Not(case, why, again) => {
                report.unjudged.push(Unjudged {
                    item: id,
                    case: case_text(case),
                    why,
                    again,
                });
                continue;
            }
            Judged::Answer(answer, text) if free_text && answer == ANSWER => {
                match judge.same_meaning(&item, &recorded_text, &text).await {
                    Ok(same) => {
                        let verdict = if same {
                            Verdict::Same
                        } else {
                            Verdict::Different
                        };
                        (Some(format!("{answer}: {text}")), verdict, None)
                    }
                    Err(e) => {
                        report.unjudged.push(Unjudged {
                            item: id,
                            case: case_text(Case::OpenQuestion),
                            why: format!("the meaning was not judged: {e:#}"),
                            again: true,
                        });
                        continue;
                    }
                }
            }
            Judged::Answer(answer, _) => {
                let verdict = if answer == option {
                    Verdict::Same
                } else {
                    Verdict::Different
                };
                (Some(answer), verdict, None)
            }
        };
        report.lines.push(Line {
            item: id,
            recorded,
            proposal,
            verdict,
            why,
        });
    }
    Ok(report)
}

/// `bug_id`, `feature_id`, `story_id` and `step` of a row of `questions`.
type Record = (Option<i64>, Option<i64>, Option<String>, String);

/// A question that a step marked (SYS-141), whose note is the answer. The pass leaves it; the
/// replay asks the run, so that its free-text answer can be compared.
async fn marked_question(db: &PgPool, item: &Item) -> Result<Option<Classified>> {
    if item.kind != QUESTION || !item.options.iter().any(|o| o == ANSWER) {
        return Ok(None);
    }
    let row: Option<Record> = sqlx::query_as(
        "select bug_id, feature_id, story_id, step from questions where inbox_item_id = $1",
    )
    .bind(item.id)
    .fetch_optional(db)
    .await?;
    let thing = match row {
        Some((Some(bug), ..)) => Thing::Bug(bug),
        Some((None, Some(feature), Some(story), _)) => Thing::Story { feature, story },
        Some((None, Some(feature), None, step)) if step == "accept" => Thing::Acceptance(feature),
        Some((None, Some(feature), None, _)) => Thing::Feature(feature),
        _ => return Ok(None),
    };
    Ok(Some(Classified {
        case: Case::OpenQuestion,
        thing,
        options: item.options.clone(),
    }))
}

/// The case of an item that was one while it was open, although no record holds it and it kept
/// no thing: the lanes unlink an item once they have read its answer.
fn lost_case(item: &Item) -> Option<Case> {
    match item.kind.as_str() {
        "intent" => Some(Case::Intent),
        "cut" => Some(Case::Cut),
        "exception" if item.options.iter().any(|o| o == "retry") => Some(Case::Retry),
        _ => None,
    }
}

/// What the pass would do with `item`, which is open.
async fn propose<A: Decider, G: GitHub, B: RunningBuild>(
    db: &PgPool,
    agent: &A,
    github: &G,
    build: &B,
    item: Item,
) -> Result<Judged> {
    let class = match marked_question(db, &item).await? {
        Some(classified) => Class::Case(classified),
        None => classify(db, item.id).await?,
    };
    let case = match &class {
        Class::Case(classified) => classified.case,
        Class::Waits(why) => {
            return Ok(match lost_case(&item) {
                Some(case) => Judged::Not(case, UNLINKED.into(), false),
                None => Judged::Open(why.clone()),
            });
        }
    };
    let verdict = judge(db, agent, github, build, Purpose::Replay, item, Ok(class)).await?;
    Ok(match verdict {
        Judging::Answer(decision) => {
            Judged::Answer(decision.answer, decision.note.unwrap_or_default())
        }
        Judging::Left(why) => Judged::Open(why),
        Judging::Later(why) => Judged::Not(case, why, true),
    })
}
