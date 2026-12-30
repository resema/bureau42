//! SYS-142, SYS-143: the gate holds work with a question and writes the answer into the
//! asking handoff (arc42 05 "Interface of question.rs", 06 and 08 "The answer in the file").

mod common;

use anyhow::{Result, bail};
use async_trait::async_trait;
use b42_bug::fakes::Fake;
use b42_bug::ports::*;
use b42_bug::question::{Gate, Work, answers, gate, parse, record};
use b42_inbox::store;
use common::TestDb;
use std::path::Path;

const BUG_PATH: &str = "docs/bugs/12/handoffs/reproduce.md";
const BRANCH: &str = "bug/12";
/// The id of the first item, so that a line naming an item cannot match by chance.
const FIRST_ITEM: i64 = 4711;

const HELD: Gate = Gate {
    held: true,
    wrote: false,
};
const FREE: Gate = Gate {
    held: false,
    wrote: false,
};
const WRITTEN: Gate = Gate {
    held: false,
    wrote: true,
};

/// A handoff with its four sections.
fn handoff(owner: &str, next: &str) -> String {
    format!(
        "# Handoff\n\n## State\nThe export drops empty rows.\n\n## Assumptions\nnone\n\n\
         ## Owner answers\n{owner}\n\n## Next\n{next}\n"
    )
}

fn one() -> String {
    handoff("none", "- QUESTION: Keep or drop the rows?")
}

fn two() -> String {
    handoff(
        "none",
        "- QUESTION: Keep or drop the rows?\n- QUESTION: Comma or tab?",
    )
}

fn repo() -> RepoRef {
    RepoRef {
        id: 1,
        name: "demo".into(),
        github: "o/demo".into(),
        default_branch: "main".into(),
    }
}

/// A fenced block of `## Owner answers`.
#[derive(Debug)]
struct Block {
    /// The last line of text before the fence.
    named: String,
    /// The line that opens the fence.
    open: String,
    body: String,
}

/// The `## ` headings outside fences, the fenced blocks of `## Owner answers` and that
/// section's lines outside them.
fn read_doc(text: &str) -> (Vec<String>, Vec<Block>, Vec<String>) {
    let mut headings: Vec<String> = Vec::new();
    let mut blocks = Vec::new();
    let mut plain: Vec<String> = Vec::new();
    let mut open: Option<(usize, String, Vec<&str>)> = None;
    for line in text.lines() {
        let in_answers = headings.last().is_some_and(|h| h == "## Owner answers");
        let ticks = line.trim().chars().take_while(|&c| c == '`').count();
        if let Some((n, _, body)) = open.as_mut() {
            if ticks >= *n && ticks == line.trim().len() {
                let (_, opening, body) = open.take().unwrap();
                if in_answers {
                    blocks.push(Block {
                        named: plain.last().cloned().unwrap_or_default(),
                        open: opening,
                        body: body.join("\n"),
                    });
                }
            } else {
                body.push(line);
            }
        } else if ticks >= 3 {
            open = Some((ticks, line.trim().to_owned(), Vec::new()));
        } else if line.starts_with("## ") {
            headings.push(line.trim_end().to_owned());
        } else if in_answers && !line.trim().is_empty() {
            plain.push(line.to_owned());
        }
    }
    assert!(open.is_none(), "a fence is left open:\n{text}");
    (headings, blocks, plain)
}

/// `text` is `before` with exactly these (item, question, note) blocks in `## Owner answers`.
fn assert_answered(before: &str, text: &str, want: &[(i64, &str, &str)]) {
    let (headings, blocks, plain) = read_doc(text);
    assert_eq!(headings, read_doc(before).0, "no section is added:\n{text}");
    assert_eq!(parse(text), parse(before), "## Next is unchanged:\n{text}");
    assert_eq!(blocks.len(), want.len(), "one block per question:\n{text}");
    for (block, (item, question, note)) in blocks.iter().zip(want) {
        assert!(
            block.named.contains(&item.to_string()),
            "the line before the block names item {item}:\n{text}"
        );
        let ticks = block.open.chars().take_while(|&c| c == '`').count();
        assert_eq!(block.open[ticks..].trim(), "text", "{text}");
        let longest = block.body.split(|c| c != '`').map(str::len).max();
        assert!(ticks > longest.unwrap_or(0), "fence too short:\n{text}");
        let q = block.body.find(question);
        let a = block.body.find(note);
        assert!(q.is_some(), "question {question:?} word for word:\n{text}");
        assert!(a.is_some(), "note {note:?} word for word:\n{text}");
        assert!(q < a, "question, then note:\n{text}");
    }
    assert!(
        !plain.iter().any(|l| l.trim().eq_ignore_ascii_case("none")),
        "the lone `none` is replaced:\n{text}"
    );
    for line in &plain {
        assert!(line.chars().count() <= 80, "long line: {line}");
    }
    let start = before.find("## Owner answers").unwrap();
    let next = before.find("## Next").unwrap();
    assert!(text.starts_with(&before[..start]), "{text}");
    assert!(text.ends_with(&before[next..]), "{text}");
}

struct World {
    db: TestDb,
    bug: i64,
    feature: i64,
    fake: Fake,
}

impl World {
    async fn new() -> World {
        let db = TestDb::migrated().await;
        db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
            .await
            .unwrap();
        db.exec(&format!(
            "alter sequence inbox_items_id_seq restart with {FIRST_ITEM}"
        ))
        .await
        .unwrap();
        let bug = sqlx::query_scalar(
            "insert into bugs (repo_id, issue_number, title, state) \
             select id, 12, 'Rows vanish', 'recorded' from repos returning id",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        let feature = sqlx::query_scalar(
            "insert into features (repo_id, issue_number, title, state) \
             select id, 54, 'CSV export', 'building' from repos returning id",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap();
        for (position, story) in [(0i32, "csv"), (1, "tsv")] {
            sqlx::query(
                "insert into stories \
                 (feature_id, story_id, position, n, title, paths, spec, branch) \
                 values ($1, $2, $3, $3 + 1, 'Write the file', '{a}', 's', 'story/54/x')",
            )
            .bind(feature)
            .bind(story)
            .bind(position)
            .execute(&db.pool)
            .await
            .unwrap();
        }
        sqlx::query("insert into accepts (feature_id) values ($1)")
            .bind(feature)
            .execute(&db.pool)
            .await
            .unwrap();
        World {
            db,
            bug,
            feature,
            fake: Fake::default(),
        }
    }

    fn story(&self, id: &str) -> Work {
        Work::Story {
            feature: self.feature,
            story: id.into(),
        }
    }

    /// Record the questions of `text` as an accepted step does: the branch has the file and
    /// the database its copy. Returns the item ids.
    async fn ask(
        &self,
        work: &Work,
        step: Step,
        branch: Option<&str>,
        path: &str,
        text: &str,
    ) -> Vec<i64> {
        let mut tx = self.db.pool.begin().await.unwrap();
        let ids = record(&mut tx, work, step, branch, path, text)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        if branch.is_some() {
            self.put(path, text);
        }
        self.store(work, step, text).await;
        ids
    }

    /// `ask` for the bug's Reproduce step.
    async fn ask_bug(&self, text: &str) -> Vec<i64> {
        let work = Work::Bug(self.bug);
        self.ask(&work, Step::Reproduce, Some(BRANCH), BUG_PATH, text)
            .await
    }

    async fn store(&self, work: &Work, step: Step, text: &str) {
        let sql = match work {
            Work::Bug(_) => "update bugs set handoff = $2, handoff_step = $3 where id = $1",
            Work::Feature(_) => "update features set handoff = $2, handoff_step = $3 where id = $1",
            Work::Story { .. } => {
                "update stories set handoff = $2, handoff_step = $3 \
                 where feature_id = $1 and story_id = $4"
            }
            Work::Acceptance(_) => {
                "update accepts set handoff = $2 where feature_id = $1 and $3::text is not null"
            }
        };
        let (id, story) = self.key(work);
        let mut query = sqlx::query(sql).bind(id).bind(text).bind(step.as_str());
        if let Some(story) = story {
            query = query.bind(story);
        }
        let done = query.execute(&self.db.pool).await.unwrap();
        assert_eq!(done.rows_affected(), 1);
    }

    fn key(&self, work: &Work) -> (i64, Option<String>) {
        match work {
            Work::Bug(id) | Work::Feature(id) | Work::Acceptance(id) => (*id, None),
            Work::Story { feature, story } => (*feature, Some(story.clone())),
        }
    }

    async fn stored(&self, work: &Work) -> String {
        let sql = match work {
            Work::Bug(_) => "select handoff from bugs where id = $1",
            Work::Feature(_) => "select handoff from features where id = $1",
            Work::Story { .. } => {
                "select handoff from stories where feature_id = $1 and story_id = $2"
            }
            Work::Acceptance(_) => "select handoff from accepts where feature_id = $1",
        };
        let (id, story) = self.key(work);
        let mut query = sqlx::query_scalar(sql).bind(id);
        if let Some(story) = story {
            query = query.bind(story);
        }
        query.fetch_one(&self.db.pool).await.unwrap()
    }

    async fn answer(&self, item: i64, note: &str) {
        store::answer(&self.db.pool, item, "answer", Some(note))
            .await
            .unwrap();
    }

    async fn gate(&self, work: &Work) -> Gate {
        gate(&self.db.pool, &self.fake, &repo(), work)
            .await
            .unwrap()
    }

    async fn answers(&self, work: &Work) -> Option<String> {
        answers(&self.db.pool, work).await.unwrap()
    }

    fn put(&self, path: &str, text: &str) {
        self.fake.with(|s| s.files.insert(path.into(), text.into()));
    }

    fn file(&self, path: &str) -> Option<String> {
        self.fake.with(|s| s.files.get(path).cloned())
    }

    fn commits(&self) -> usize {
        self.fake.with(|s| s.branch_commits.len())
    }

    /// The ids of the items whose questions are settled.
    async fn settled(&self) -> Vec<i64> {
        sqlx::query_scalar(
            "select inbox_item_id from questions where settled_at is not null \
             order by inbox_item_id",
        )
        .fetch_all(&self.db.pool)
        .await
        .unwrap()
    }
}

/// A `CodeHost` that only reads, by way of a `Fake`; `$extra` adds methods.
macro_rules! reading_host {
    ($name:ident, $($extra:tt)*) => {
        struct $name<'a>(&'a Fake);

        #[async_trait]
        impl CodeHost for $name<'_> {
            async fn read_file(
                &self,
                repo: &RepoRef,
                git_ref: &str,
                path: &str,
            ) -> Result<Option<String>> {
                self.0.read_file(repo, git_ref, path).await
            }
            async fn list_dir(&self, _: &RepoRef, _: &str, _: &str) -> Result<Vec<String>> {
                bail!("not used")
            }
            async fn push_branch(
                &self,
                _: &RepoRef,
                _: &Path,
                _: &str,
                _: bool,
            ) -> Result<String> {
                bail!("not used")
            }
            async fn pr_files(&self, _: &RepoRef, _: i32) -> Result<Vec<String>> {
                bail!("not used")
            }
            async fn pr_head_sha(&self, _: &RepoRef, _: i32) -> Result<String> {
                bail!("not used")
            }
            async fn main_head(&self, _: &RepoRef) -> Result<String> {
                bail!("not used")
            }
            async fn ci_status(&self, _: &RepoRef, _: &str) -> Result<CiStatus> {
                bail!("not used")
            }
            async fn ci_tests(
                &self,
                _: &RepoRef,
                _: &str,
            ) -> Result<Result<Vec<TestCase>, String>> {
                bail!("not used")
            }
            async fn test_report(&self, _: &RepoRef, _: &str) -> Result<Report> {
                bail!("not used")
            }
            async fn parent_sha(&self, _: &RepoRef, _: &str) -> Result<String> {
                bail!("not used")
            }
            async fn open_pr(&self, _: &RepoRef, _: &str, _: &str, _: &str) -> Result<i32> {
                bail!("not used")
            }
            async fn edit_pr_body(&self, _: &RepoRef, _: i32, _: &str) -> Result<()> {
                bail!("not used")
            }
            async fn branch_commits(&self, _: &RepoRef, _: &str) -> Result<Vec<BranchCommit>> {
                bail!("not used")
            }
            async fn pr_merge_sha(&self, _: &RepoRef, _: i32) -> Result<Option<String>> {
                bail!("not used")
            }
            async fn main_ci_status(&self, _: &RepoRef, _: &str) -> Result<CiStatus> {
                bail!("not used")
            }
            $($extra)*
        }
    };
}

// Keeps the default file commit of the port.
reading_host!(NoCommit,);

// Another writer changes the file between the read and the commit.
reading_host!(
    Raced,
    async fn commit_file(
        &self,
        repo: &RepoRef,
        branch: &str,
        path: &str,
        read: &str,
        text: &str,
        message: &str,
    ) -> Result<()> {
        self.0.with(|s| {
            let file = s.files.get_mut(path).unwrap();
            file.push_str("- A later note.\n");
        });
        self.0
            .commit_file(repo, branch, path, read, text, message)
            .await
    }
);

#[tokio::test]
async fn work_without_a_question_is_free_and_nothing_is_written() {
    let w = World::new().await;
    assert_eq!(w.gate(&Work::Bug(w.bug)).await, FREE);
    assert_eq!(w.commits(), 0);
    assert_eq!(w.answers(&Work::Bug(w.bug)).await, None);
    w.db.drop().await;
}

#[tokio::test]
async fn work_is_held_while_its_question_is_open() {
    let w = World::new().await;
    let text = one();
    w.ask_bug(&text).await;
    let work = Work::Bug(w.bug);
    for _ in 0..3 {
        assert_eq!(w.gate(&work).await, HELD);
    }
    assert_eq!(w.commits(), 0);
    assert_eq!(w.file(BUG_PATH).unwrap(), text);
    assert_eq!(w.stored(&work).await, text);
    assert!(w.settled().await.is_empty());
    assert_eq!(w.answers(&work).await, None);
    w.db.drop().await;
}

#[tokio::test]
async fn work_is_held_after_only_one_of_two_questions_is_answered() {
    let w = World::new().await;
    let text = two();
    let ids = w.ask_bug(&text).await;
    let work = Work::Bug(w.bug);
    w.answer(ids[1], "Tab.").await;
    assert_eq!(w.gate(&work).await, HELD);
    assert_eq!(w.commits(), 0);
    assert_eq!(w.file(BUG_PATH).unwrap(), text);
    assert_eq!(w.stored(&work).await, text);
    assert!(w.settled().await.is_empty());
    assert_eq!(w.answers(&work).await, None);
    w.db.drop().await;
}

#[tokio::test]
async fn two_answered_questions_are_written_in_one_commit() {
    let w = World::new().await;
    let text = two();
    let ids = w.ask_bug(&text).await;
    let work = Work::Bug(w.bug);
    w.answer(ids[1], "Tab.").await;
    w.answer(ids[0], "Keep them.").await;

    assert_eq!(w.gate(&work).await, WRITTEN);
    assert_eq!(w.commits(), 1);
    let file = w.file(BUG_PATH).unwrap();
    assert_answered(
        &text,
        &file,
        &[
            (ids[0], "Keep or drop the rows?", "Keep them."),
            (ids[1], "Comma or tab?", "Tab."),
        ],
    );
    assert_eq!(w.stored(&work).await, file);
    assert_eq!(w.settled().await, ids);
    let got = w.answers(&work).await.expect("the settled answers");
    for part in [
        "Keep or drop the rows?",
        "Keep them.",
        "Comma or tab?",
        "Tab.",
    ] {
        assert!(got.contains(part), "{part}: {got}");
    }

    assert_eq!(w.gate(&work).await, FREE);
    assert_eq!(w.commits(), 1);
    assert_eq!(w.file(BUG_PATH).unwrap(), file);
    assert_eq!(w.stored(&work).await, file);
    w.db.drop().await;
}

#[tokio::test]
async fn text_already_under_owner_answers_is_kept() {
    let w = World::new().await;
    let note = "The owner's note: none of the old files matter.";
    let text = handoff(note, "- QUESTION: Keep or drop the rows?");
    let ids = w.ask_bug(&text).await;
    w.answer(ids[0], "Keep them.").await;

    assert_eq!(w.gate(&Work::Bug(w.bug)).await, WRITTEN);
    let file = w.file(BUG_PATH).unwrap();
    let (headings, blocks, plain) = read_doc(&file);
    assert_eq!(headings, read_doc(&text).0);
    assert!(plain.iter().any(|l| l == note), "{file}");
    assert_eq!(blocks.len(), 1, "{file}");
    assert!(blocks[0].body.contains("Keep them."), "{file}");
    w.db.drop().await;
}

#[tokio::test]
async fn a_note_with_backticks_and_a_heading_line_stays_inside_its_fence() {
    let w = World::new().await;
    let question = "Use ``` or ~~~ around `code`?";
    let text = handoff("none", &format!("- QUESTION: {question}"));
    let ids = w.ask_bug(&text).await;
    assert_eq!(ids.len(), 1);
    let note = "Run `b42` like this:\n```\n## Next\n- QUESTION: Not asked?\n```\n\
                ````` five\n## Owner answers\nnone";
    w.answer(ids[0], note).await;

    assert_eq!(w.gate(&Work::Bug(w.bug)).await, WRITTEN);
    let file = w.file(BUG_PATH).unwrap();
    assert_answered(&text, &file, &[(ids[0], question, note)]);
    assert_eq!(w.stored(&Work::Bug(w.bug)).await, file);
    w.db.drop().await;
}

#[tokio::test]
async fn only_the_answer_answer_settles_a_question() {
    let w = World::new().await;
    let text = two();
    let ids = w.ask_bug(&text).await;
    let work = Work::Bug(w.bug);
    w.answer(ids[0], "Keep them.").await;
    // As the withdrawal of dropped work closes an item (arc42 06).
    sqlx::query(
        "update inbox_items set options = options || '{cleared}', answer = 'cleared', \
         answered_at = now() where id = $1",
    )
    .bind(ids[1])
    .execute(&w.db.pool)
    .await
    .unwrap();

    assert_eq!(w.gate(&work).await, HELD);
    assert_eq!(w.commits(), 0);
    assert_eq!(w.file(BUG_PATH).unwrap(), text);
    assert_eq!(w.stored(&work).await, text);
    assert!(w.settled().await.is_empty());
    w.db.drop().await;
}

#[tokio::test]
async fn each_handoff_is_written_when_all_its_own_questions_are_answered() {
    let w = World::new().await;
    let work = Work::Bug(w.bug);
    let first = one();
    let reproduce = w.ask_bug(&first).await;
    let second = handoff("none", "- QUESTION: Comma or tab?");
    let fix_path = "docs/bugs/12/handoffs/fix.md";
    let fix = w
        .ask(&work, Step::Fix, Some(BRANCH), fix_path, &second)
        .await;
    w.answer(reproduce[0], "Keep them.").await;

    let got = w.gate(&work).await;
    assert_eq!(
        got,
        Gate {
            held: true,
            wrote: true
        }
    );
    assert_eq!(w.commits(), 1);
    assert_answered(
        &first,
        &w.file(BUG_PATH).unwrap(),
        &[(reproduce[0], "Keep or drop the rows?", "Keep them.")],
    );
    assert_eq!(w.file(fix_path).unwrap(), second);
    assert_eq!(w.settled().await, reproduce);

    w.answer(fix[0], "Tab.").await;
    assert_eq!(w.gate(&work).await, WRITTEN);
    assert_eq!(w.commits(), 2);
    let file = w.file(fix_path).unwrap();
    assert_answered(&second, &file, &[(fix[0], "Comma or tab?", "Tab.")]);
    assert_eq!(w.stored(&work).await, file);
    assert_eq!(w.settled().await, [reproduce[0], fix[0]]);
    w.db.drop().await;
}

#[tokio::test]
async fn with_no_branch_the_answer_is_written_to_the_stored_copy_only() {
    let w = World::new().await;
    let work = w.story("csv");
    let text = one();
    let path = "docs/features/54/handoffs/csv-test.md";
    // A Test step ending `satisfied` commits nothing.
    let ids = w.ask(&work, Step::Test, None, path, &text).await;
    w.answer(ids[0], "Keep them.").await;

    assert_eq!(w.gate(&work).await, WRITTEN);
    assert_eq!(w.commits(), 0);
    assert_eq!(w.file(path), None);
    assert_answered(
        &text,
        &w.stored(&work).await,
        &[(ids[0], "Keep or drop the rows?", "Keep them.")],
    );
    assert_eq!(w.settled().await, ids);
    w.db.drop().await;
}

#[tokio::test]
async fn with_the_branch_or_file_gone_the_answer_is_written_to_the_stored_copy_only() {
    let w = World::new().await;
    let work = Work::Bug(w.bug);
    let text = one();
    let ids = w.ask_bug(&text).await;
    w.fake.with(|s| s.files.remove(BUG_PATH));
    w.answer(ids[0], "Keep them.").await;

    assert_eq!(w.gate(&work).await, WRITTEN);
    assert_eq!(w.commits(), 0);
    assert_eq!(w.file(BUG_PATH), None, "a gone file is not made again");
    assert_answered(
        &text,
        &w.stored(&work).await,
        &[(ids[0], "Keep or drop the rows?", "Keep them.")],
    );
    assert_eq!(w.settled().await, ids);
    w.db.drop().await;
}

#[tokio::test]
async fn a_failed_commit_leaves_the_rows_unsettled_and_the_next_pass_tries_again() {
    let w = World::new().await;
    let work = Work::Bug(w.bug);
    let text = one();
    let ids = w.ask_bug(&text).await;
    w.answer(ids[0], "Keep them.").await;

    if let Ok(got) = gate(&w.db.pool, &NoCommit(&w.fake), &repo(), &work).await {
        assert_eq!(got, HELD);
    }
    assert!(w.settled().await.is_empty());
    assert_eq!(w.commits(), 0);
    assert_eq!(w.file(BUG_PATH).unwrap(), text);
    assert_eq!(w.stored(&work).await, text);
    assert_eq!(w.answers(&work).await, None);

    assert_eq!(w.gate(&work).await, WRITTEN);
    assert_eq!(w.commits(), 1);
    assert_eq!(w.settled().await, ids);
    w.db.drop().await;
}

#[tokio::test]
async fn a_file_changed_since_it_was_read_is_not_overwritten() {
    let w = World::new().await;
    let work = Work::Bug(w.bug);
    let text = one();
    let ids = w.ask_bug(&text).await;
    w.answer(ids[0], "Keep them.").await;

    if let Ok(got) = gate(&w.db.pool, &Raced(&w.fake), &repo(), &work).await {
        assert_eq!(got, HELD);
    }
    let changed = format!("{text}- A later note.\n");
    assert_eq!(w.file(BUG_PATH).unwrap(), changed);
    assert_eq!(w.commits(), 0);
    assert!(w.settled().await.is_empty());

    assert_eq!(w.gate(&work).await, WRITTEN);
    assert_answered(
        &changed,
        &w.file(BUG_PATH).unwrap(),
        &[(ids[0], "Keep or drop the rows?", "Keep them.")],
    );
    w.db.drop().await;
}

#[tokio::test]
async fn a_second_try_after_the_commit_adds_nothing_twice() {
    let w = World::new().await;
    let work = Work::Bug(w.bug);
    let text = two();
    let ids = w.ask_bug(&text).await;
    w.answer(ids[0], "Keep them.").await;
    w.answer(ids[1], "Tab.").await;
    assert_eq!(w.gate(&work).await, WRITTEN);
    let file = w.file(BUG_PATH).unwrap();

    // A crash after the commit: neither the stored copy nor the rows were saved.
    w.store(&work, Step::Reproduce, &text).await;
    w.db.exec("update questions set settled_at = null")
        .await
        .unwrap();

    assert!(!w.gate(&work).await.held);
    assert_eq!(w.commits(), 1);
    assert_eq!(w.file(BUG_PATH).unwrap(), file);
    assert_eq!(w.stored(&work).await, file);
    assert_eq!(w.settled().await, ids);
    w.db.drop().await;
}

#[tokio::test]
async fn each_kind_of_work_is_held_by_its_own_question_and_gets_its_own_answer() {
    let w = World::new().await;
    let cases = [
        (Work::Feature(w.feature), Step::Design, "design"),
        (w.story("csv"), Step::Build, "csv-build"),
        (Work::Acceptance(w.feature), Step::Accept, "accept"),
    ];
    for (work, step, name) in cases {
        let path = format!("docs/features/54/handoffs/{name}.md");
        let text = handoff("none", &format!("- QUESTION: Asked by {name}?"));
        let ids = w.ask(&work, step, Some("b"), &path, &text).await;
        assert_eq!(w.gate(&work).await, HELD, "{work:?}");
        // Neither the bug nor the other story is held.
        assert_eq!(w.gate(&Work::Bug(w.bug)).await, FREE);
        assert_eq!(w.gate(&w.story("tsv")).await, FREE);
        let note = format!("Answer to {name}.");
        w.answer(ids[0], &note).await;
        assert_eq!(w.gate(&work).await, WRITTEN, "{work:?}");
        let file = w.file(&path).unwrap();
        let question = format!("Asked by {name}?");
        assert_answered(&text, &file, &[(ids[0], &question, &note)]);
        assert_eq!(w.stored(&work).await, file, "{work:?}");
    }
    assert_eq!(w.commits(), 3);
    w.db.drop().await;
}

#[tokio::test]
async fn a_story_question_and_an_accept_question_hold_only_their_own_work() {
    let w = World::new().await;
    let text = one();
    let story = w.story("csv");
    w.ask(&story, Step::Test, Some("s"), "s.md", &text).await;
    assert_eq!(w.gate(&Work::Feature(w.feature)).await, FREE);
    assert_eq!(w.gate(&Work::Acceptance(w.feature)).await, FREE);
    assert_eq!(w.gate(&w.story("tsv")).await, FREE);
    assert_eq!(w.gate(&story).await, HELD);

    let accept = Work::Acceptance(w.feature);
    w.ask(&accept, Step::Accept, Some("a"), "a.md", &text).await;
    assert_eq!(w.gate(&Work::Feature(w.feature)).await, FREE);
    assert_eq!(w.gate(&w.story("tsv")).await, FREE);
    assert_eq!(w.gate(&accept).await, HELD);
    w.db.drop().await;
}

#[tokio::test]
async fn answers_of_a_story_and_an_acceptance_include_the_features_own() {
    let w = World::new().await;
    let feature = Work::Feature(w.feature);
    let accept = Work::Acceptance(w.feature);
    let csv = w.story("csv");
    let tsv = w.story("tsv");
    for (work, step, name) in [
        (&feature, Step::Design, "feature"),
        (&csv, Step::Build, "csv"),
        (&tsv, Step::Build, "tsv"),
        (&accept, Step::Accept, "accept"),
    ] {
        let text = handoff("none", &format!("- QUESTION: Asked by {name}?"));
        let ids = w
            .ask(work, step, Some("b"), &format!("{name}.md"), &text)
            .await;
        w.answer(ids[0], &format!("Note for {name}.")).await;
        assert_eq!(w.gate(work).await, WRITTEN);
    }

    for (work, own) in [
        (&feature, vec!["feature"]),
        (&csv, vec!["feature", "csv"]),
        (&tsv, vec!["feature", "tsv"]),
        (&accept, vec!["feature", "accept"]),
    ] {
        let got = w.answers(work).await.expect("answers");
        for name in ["feature", "csv", "tsv", "accept"] {
            let want = own.contains(&name);
            for part in [format!("Asked by {name}?"), format!("Note for {name}.")] {
                assert_eq!(got.contains(&part), want, "{work:?} {part}: {got}");
            }
        }
    }
    assert_eq!(w.answers(&Work::Bug(w.bug)).await, None);
    w.db.drop().await;
}

#[tokio::test]
async fn the_default_file_commit_of_a_code_host_is_an_error() {
    let fake = Fake::default();
    fake.with(|s| s.files.insert("a.md".into(), "old\n".into()));
    let got = NoCommit(&fake)
        .commit_file(&repo(), BRANCH, "a.md", "old\n", "new\n", "Answer")
        .await;
    assert!(got.is_err());
}

#[tokio::test]
async fn the_fake_commits_a_file_only_if_it_is_still_as_read() {
    let fake = Fake::default();
    fake.with(|s| s.files.insert("a.md".into(), "old\n".into()));
    let repo = repo();

    let stale = fake
        .commit_file(&repo, BRANCH, "a.md", "older\n", "new\n", "Answer")
        .await;
    assert!(stale.is_err());
    let gone = fake
        .commit_file(&repo, BRANCH, "b.md", "old\n", "new\n", "Answer")
        .await;
    assert!(gone.is_err());
    fake.with(|s| {
        assert_eq!(s.files["a.md"], "old\n");
        assert!(!s.files.contains_key("b.md"));
        assert!(s.branch_commits.is_empty());
    });

    fake.commit_file(&repo, BRANCH, "a.md", "old\n", "new\n", "Answer")
        .await
        .unwrap();
    fake.with(|s| {
        assert_eq!(s.files["a.md"], "new\n");
        assert_eq!(
            s.branch_commits,
            [BranchCommit {
                message: "Answer".into(),
                merge: false
            }]
        );
    });
}
