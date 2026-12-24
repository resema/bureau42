//! Fixed fake data for `b42 board --demo` and `b42 steps --demo`, the same
//! as the click dummy (docs/design/prototypes/board).

use crate::inbox::InboxItem;
use crate::model::*;
use crate::plan::{Epic, PlanView, Story};
use crate::prs::{self, PrInput, PrKind, PrsView};
use crate::steps::{self, BugRow, FeatureRow};

pub fn board() -> BoardView {
    let run = |reference: &str, step: &str, id: i64, secs: u64, cost: f64, note: &str| Running {
        reference: reference.into(),
        step: step.into(),
        run_id: Some(id),
        elapsed_secs: secs,
        cost_pu: Some(cost),
        note: note.into(),
        typed_into: false,
        blocked: false,
    };
    let wait = |reference: &str, step: &str, secs: u64, note: &str| Running {
        reference: reference.into(),
        step: step.into(),
        run_id: None,
        elapsed_secs: secs,
        cost_pu: None,
        note: note.into(),
        typed_into: false,
        blocked: false,
    };
    let shipped = |reference: &str, title: &str, minutes: f64, pr: u64, commit: &str| Shipped {
        reference: reference.into(),
        title: title.into(),
        minutes,
        pr,
        commit: commit.into(),
        typed_into: false,
    };
    BoardView {
        needs_you: vec![
            NeedsYou {
                id: 21,
                reference: "demo#21".into(),
                kind: "intent".into(),
                title: "gift wrapping".into(),
                options: vec!["approve".into(), "send back".into(), "drop".into()],
                age_secs: 240,
                detail: None,
            },
            NeedsYou {
                id: 16,
                reference: "demo#16".into(),
                kind: "exception".into(),
                title: "CI red after retry".into(),
                options: vec!["retry".into(), "drop".into()],
                age_secs: 720,
                detail: None,
            },
            NeedsYou {
                id: 29,
                reference: "PR #29".into(),
                kind: "decision".into(),
                title: "Q2: may the board chat act?".into(),
                options: vec!["B".into(), "A".into(), "C".into()],
                age_secs: 120,
                detail: Some("2 of 3 open".into()),
            },
        ],
        running: vec![
            run("demo#23", "shape", 35, 95, 0.05, "VAT inside gross"),
            Running {
                typed_into: true,
                ..run("demo#17", "fix", 34, 41, 0.02, "")
            },
            wait("demo#18", "waiting for CI", 180, "on 5b6f9a5"),
            wait("queue", "PR #19", 60, "CI on main"),
        ],
        shipped_today: vec![
            shipped("demo#10", "rounding of exact halves", 3.5, 11, "5dc864b"),
            shipped("demo#12", "discount loses a cent", 3.0, 13, "aebd86f"),
            shipped("demo#14", "odd VAT rates rounded", 3.0, 15, "b25bcb1"),
        ],
        shipped_cost_pu: 0.22,
        daemon: DaemonStatus {
            alive: true,
            detail: "last pass ok 18:29:40".into(),
        },
    }
}

/// The inbox pane's items, as in the click dummy.
pub fn inbox() -> Vec<InboxItem> {
    let item = |id: i64,
                reference: &str,
                kind: &str,
                title: &str,
                body: &str,
                options: &[&str],
                age_secs: u64| {
        InboxItem {
            id,
            reference: reference.into(),
            kind: kind.into(),
            title: title.into(),
            body: body.into(),
            options: options.iter().map(|o| (*o).into()).collect(),
            age_secs,
        }
    };
    vec![
        item(
            21,
            "demo#21",
            "intent",
            "Gift wrapping: is this what you meant?",
            "Feature demo#21 \"Gift wrapping\" is shaped. The intent the Shape step wrote:\n\nAdd a gift-wrapping option at checkout. It adds a fixed fee of 14.28 to the gross total.\n\nAcceptance demo:\n  given a basket of 100.00\n  when gift wrapping is chosen\n  then the total is 114.28\n\nWhat each answer does:\n- approve: Design runs next\n- send back: Shape runs again with your note\n- drop: the feature is dropped",
            &["approve", "send back", "drop"],
            240,
        ),
        item(
            16,
            "demo#16",
            "exception",
            "The fix for demo#16 is still red after one retry.",
            "Bug demo#16 stopped.\n\nWhat happened: the fix is still red after one retry.\n\nWhat was tried: the fix step ran twice. The error text:\n\nvat::odd_rates fails after the fix.\n\nWhat each option does:\n- retry: run the step again with the error text above as new input\n- drop: leave the bug stopped, nothing more runs",
            &["retry", "drop"],
            720,
        ),
        // U10 (Q6 B): a decision item, as the click dummy shows it.
        item(
            29,
            "PR #29",
            "decision",
            "Q2: may the board chat act?",
            "The board has a chat pane. The question is how far the chat may go when you ask it to deal with an inbox item.\n\nOptions:\nB  Act on your yes: it may answer an inbox item or start a retry only after you say yes in the chat (recommended)\nA  Explain only: it reads state and transcripts; it never runs a b42 command that changes anything\nC  Act freely: it answers inbox items itself\n\nYour answer and note are committed to the document. The change merges only on your say.",
            &["B", "A", "C"],
            120,
        ),
    ]
}

pub fn steps() -> steps::StepsView {
    let feature = |r: &str, state: &str, needs: bool, shape: bool| FeatureRow {
        reference: r.into(),
        state: state.into(),
        resume_state: None,
        shape_running: shape,
        needs_you: needs,
    };
    let bug = |r: &str, state: &str, resume: Option<&str>, fix: bool, needs: bool| BugRow {
        reference: r.into(),
        state: state.into(),
        resume_state: resume.map(Into::into),
        fix_running: fix,
        needs_you: needs,
    };
    steps::build(
        &[
            feature("demo#25", "idea", false, false),
            feature("demo#23", "idea", false, true),
            feature("demo#21", "shaped", true, false),
            feature("demo#20", "planned", false, false),
        ],
        &[
            bug("demo#17", "fixing", None, true, false),
            bug("demo#16", "exception", Some("red"), false, true),
            bug("demo#18", "fixing", None, false, false),
            bug("demo#19", "queued", None, false, false),
            bug("demo#10", "done", None, false, false),
            bug("demo#12", "done", None, false, false),
            bug("demo#14", "done", None, false, false),
        ],
    )
}

/// The click dummy's plan tab: one planned epic with four stories, three
/// epics earlier on the way (no slices yet).
pub fn plan() -> PlanView {
    let story = |id: &str, title: &str, after: &[&str], paths: usize, state: &str| Story {
        id: id.into(),
        title: title.into(),
        after: after.iter().map(|s| s.to_string()).collect(),
        paths,
        state: state.into(),
    };
    let epic = |r: &str, title: &str, state: &str, stories: Vec<Story>| Epic {
        reference: r.into(),
        title: title.into(),
        state: state.into(),
        stories,
    };
    PlanView {
        epics: vec![
            epic(
                "demo#20",
                "VAT lines on the invoice",
                "planned",
                vec![
                    story("S1", "VAT amount per rate in the model", &[], 2, "shipped"),
                    story(
                        "S2",
                        "invoice prints one line per rate",
                        &["S1"],
                        2,
                        "building",
                    ),
                    story(
                        "S3",
                        "rounding per line, not per total",
                        &["S1"],
                        1,
                        "ready",
                    ),
                    story(
                        "S4",
                        "demo: 7.7 % and 2.5 % on one invoice",
                        &["S2", "S3"],
                        1,
                        "waiting",
                    ),
                ],
            ),
            epic("demo#21", "gift wrapping", "shaped", vec![]),
            epic("demo#23", "VAT inside gross", "idea", vec![]),
            epic("demo#25", "discount percentage", "idea", vec![]),
        ],
    }
}

/// The PRs pane with fake data: the same items as the steps panel, each with the brief
/// its newest handoff would give.
pub fn prs() -> PrsView {
    let handoff = |state: &str, assumption: &str, next: &str| {
        format!(
            "## State\n{state}\n\n## Assumptions\n- ASSUMPTION: {assumption}\n\n\
             ## Owner answers\nnone\n\n## Next\n{next}\n"
        )
    };
    let pr = |kind, number, reference: &str, state: &str, resume: Option<&str>| PrInput {
        kind,
        number,
        reference: reference.into(),
        state: state.into(),
        resume_state: resume.map(Into::into),
        running_step: None,
        queue_state: None,
        green: false,
        handoff: String::new(),
        handoff_step: None,
    };
    let mut queued = pr(PrKind::Bug, 19, "demo#19", "queued", None);
    queued.green = true;
    queued.handoff = handoff(
        "The fix makes `abs(total)` the result for a zero discount.",
        "a discount equal to the subtotal is the only case",
        "The merge queue runs CI on main, then merges.",
    );
    queued.handoff_step = Some("fix".into());
    let mut shaped = pr(PrKind::Feature, 22, "demo#21", "shaped", None);
    shaped.handoff = handoff(
        "feature.md has a vision, two assumptions and one acceptance scenario.",
        "comma separated, one row per item",
        "T1: approve, send back or drop the intent.",
    );
    shaped.handoff_step = Some("shape".into());
    let mut fixing = pr(PrKind::Bug, 24, "demo#17", "fixing", None);
    fixing.running_step = Some("fix".into());
    fixing.green = false;
    let mut stopped = pr(PrKind::Bug, 26, "demo#16", "exception", Some("red"));
    stopped.handoff = handoff(
        "The fix is still red after one retry.",
        "the odd VAT rates are the only failing case",
        "Retry the fix with the error text, or drop the bug.",
    );
    stopped.handoff_step = Some("fix".into());
    prs::build(&[queued, shaped, fixing, stopped])
}
