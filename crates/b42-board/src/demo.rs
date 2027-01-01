//! Fixed fake data for `b42 board --demo` and `b42 steps --demo`, the same
//! as the click dummy (docs/design/prototypes/board).

use crate::cost::{self, CiToday, CostInput, CostView, ExtraKind, KindInput, RunInput};
use crate::dbpane::{self, DbInput, DbView, TableRow};
use crate::inbox::InboxItem;
use crate::model::*;
use crate::plan::{Bug, Feature, MilestoneNode, PlanView, Story, Waiting};
use crate::prs::{self, PrInput, PrKind, PrsView};
use crate::steps::{self, BugRow, FeatureRow};
use b42_feature::requirements::{Requirement, RequirementStory, Status};
use b42_feature::roadmap::Column;
use b42_store::usage::PlanWindow;
use std::collections::BTreeMap;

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
                reference: "demo F21".into(),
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
                detail: Some("1 of 3 open".into()),
            },
        ],
        running: vec![
            run("demo F23", "shape", 35, 95, 0.05, "VAT inside gross"),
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
        first: None,
        auto: None,
        critical: Vec::new(),
        paused: None,
        limits: None,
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
            "demo F21",
            "intent",
            "Gift wrapping: is this what you meant?",
            "Shape (run 32) wrote the intent:\nAdd a gift-wrapping option at checkout. It adds a fixed fee of 14.28 to the gross total.\n\nAcceptance demo:\ngiven a basket of 100.00\nwhen gift wrapping is chosen\nthen the total is 114.28",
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
            feature("demo F25", "idea", false, false),
            feature("demo F23", "idea", false, true),
            feature("demo F21", "shaped", true, false),
            feature("demo F20", "planned", false, false),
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

/// The requirements of the drawing's F20, with the stories that build each.
fn vat_requirements() -> BTreeMap<(String, String), Requirement> {
    let states = ["shipped", "building", "ready", "waiting"];
    let requirement = |id: &str, title: &str, text: &str, links: &[&str], built: &[i32]| {
        let shipped = built.iter().filter(|&&n| n == 1).count();
        let file = if id.starts_with("StR") {
            "docs/requirements/stakeholder.md"
        } else {
            "docs/requirements/system.md"
        };
        let found = Requirement {
            id: id.into(),
            title: title.into(),
            text: text.into(),
            links: links.iter().map(|&l| l.into()).collect(),
            stories: built
                .iter()
                .map(|&n| RequirementStory {
                    feature: 20,
                    n,
                    slug: format!("S{n}"),
                    state: states[(n - 1) as usize].into(),
                })
                .collect(),
            feature: Some(20),
            file: file.into(),
            status: if shipped == built.len() {
                Status::Fulfilled
            } else {
                Status::NotYet {
                    shipped,
                    stories: built.len(),
                }
            },
        };
        (("demo".to_owned(), id.to_owned()), found)
    };
    BTreeMap::from([
        requirement(
            "StR-2",
            "See the VAT per rate",
            "The accountant sees on the invoice how much VAT each rate adds, without a calculator.",
            &["SYS-20", "SYS-21", "SYS-22"],
            &[1, 2, 3, 4],
        ),
        requirement(
            "SYS-20",
            "Amount per rate",
            "THE SYSTEM SHALL compute the VAT amount of each rate on the invoice.",
            &["StR-2"],
            &[1],
        ),
        requirement(
            "SYS-21",
            "One line per rate",
            "WHEN an invoice has more than one VAT rate, THE SYSTEM SHALL print one line per rate \
             with its amount.",
            &["StR-2"],
            &[2, 4],
        ),
        requirement(
            "SYS-22",
            "Rounding per line",
            "THE SYSTEM SHALL round each VAT line to the cent, not only the total.",
            &["StR-2"],
            &[3],
        ),
    ])
}

/// The plan tab, with the data of the drawing `PlanRoadmap.dc.html`: two milestones and the
/// features without one.
pub fn plan() -> PlanView {
    let story = |n: i32, title: &str, state: &str| Story {
        id: format!("S{n}"),
        n,
        title: title.into(),
        after: vec![],
        paths: 1,
        state: state.into(),
    };
    let feature = |issue: i32, title: &str, state: &str, column: Column, about: &str| Feature {
        id: issue.into(),
        issue,
        reference: format!("demo F{issue}"),
        title: title.into(),
        state: state.into(),
        column,
        place: None,
        accepted_on: None,
        about: about.into(),
        stories: vec![],
        requirements: vec![],
        waits: None,
    };
    let next = |place: i64, issue: i32, title: &str, about: &str| Feature {
        place: Some(place),
        ..feature(issue, title, "idea", Column::Next, about)
    };
    let parked =
        |issue: i32, title: &str, about: &str| feature(issue, title, "idea", Column::Later, about);
    let milestone =
        |id: Option<i64>, name: &str, demo: &str, features: Vec<Feature>| MilestoneNode {
            id,
            name: name.into(),
            demo: demo.into(),
            state: "open".into(),
            features,
        };
    let total = Feature {
        accepted_on: Some("We 23 Dec".into()),
        stories: vec![story(1, "sum of the lines", "shipped")],
        ..feature(
            12,
            "invoice total",
            "accepted",
            Column::Done,
            "The invoice adds up its lines.",
        )
    };
    let vat = Feature {
        requirements: ["StR-2", "SYS-20", "SYS-21", "SYS-22"]
            .map(String::from)
            .into(),
        stories: vec![
            story(1, "VAT amount per rate", "shipped"),
            story(2, "one line per rate", "building"),
            story(3, "rounding per line", "ready"),
            story(4, "demo: two rates on one invoice", "waiting"),
        ],
        ..feature(
            20,
            "VAT lines on the invoice",
            "building",
            Column::Now,
            "One line per VAT rate, with its amount.",
        )
    };
    let wrapping = Feature {
        // The demo inbox's intent item.
        waits: Some(Waiting::Owner(21)),
        ..feature(
            21,
            "gift wrapping",
            "shaped",
            Column::Now,
            "Gift wrapping at checkout for a fixed fee.",
        )
    };
    // The open bugs of the demo's steps and PRs panes.
    let bug = |issue: i32, title: &str, state: &str| Bug {
        id: issue.into(),
        issue,
        reference: format!("demo#{issue}"),
        title: title.into(),
        state: state.into(),
        chosen: false,
    };
    PlanView {
        agents: Default::default(),
        bugs: vec![
            bug(16, "CI red after retry", "exception"),
            bug(17, "round per line", "fixing"),
            bug(19, "zero discount", "queued"),
        ],
        requirements: vat_requirements(),
        milestones: vec![
            milestone(
                Some(1),
                "VAT on the invoice",
                "An invoice shows the VAT per rate.",
                vec![
                    total,
                    vat,
                    next(
                        1,
                        24,
                        "VAT inside a gross price",
                        "Split a gross price into net and VAT.",
                    ),
                ],
            ),
            milestone(
                Some(2),
                "gift orders",
                "A customer can send an order as a gift.",
                vec![
                    wrapping,
                    next(3, 23, "gift message", "A short text printed on a card."),
                    parked(
                        26,
                        "gift receipt without prices",
                        "A receipt the receiver may see.",
                    ),
                ],
            ),
            milestone(
                None,
                "no milestone",
                "",
                vec![
                    next(
                        2,
                        25,
                        "discount percentage",
                        "Show how many percent a discount is.",
                    ),
                    parked(27, "export to CSV", "All invoices of a month as one file."),
                ],
            ),
        ],
    }
}

/// The PRs pane with fake data: the same items as the steps panel, each with the brief
/// its newest handoff would give.
pub fn prs() -> PrsView {
    let handoff = |state: &str, assumption: &str, next: &str| {
        format!(
            "## State\n{state}\n\n## Assumptions\n- ASSUMPTION: {assumption}\n\n\
             ## Owner answers\nNone yet.\n\n## Next\n{next}\n"
        )
    };
    let pr = |kind,
              number,
              reference: &str,
              title: &str,
              age_secs,
              state: &str,
              resume: Option<&str>| PrInput {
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
        title: title.into(),
        age_secs,
    };
    let mut queued = pr(
        PrKind::Bug,
        19,
        "demo#19",
        "zero discount",
        60,
        "queued",
        None,
    );
    queued.green = true;
    queued.handoff = handoff(
        "The fix makes `abs(total)` the result for a zero discount.",
        "a discount equal to the subtotal is the only case",
        "The merge queue runs CI on main, then merges.",
    );
    queued.handoff_step = Some("fix".into());
    let mut shaped = pr(
        PrKind::Feature,
        22,
        "demo F21",
        "gift wrapping",
        240,
        "shaped",
        None,
    );
    shaped.handoff = handoff(
        "An option at checkout adds a fixed 14.28 to the gross total: 100.00 becomes 114.28.",
        "The fee already includes VAT.",
        "You approve the intent, then Design.",
    );
    shaped.handoff_step = Some("shape".into());
    let mut fixing = pr(
        PrKind::Bug,
        24,
        "demo#17",
        "round per line",
        180,
        "fixing",
        None,
    );
    // The fix is pushed and no step runs: CI decides.
    fixing.green = false;
    let mut stopped = pr(
        PrKind::Bug,
        26,
        "demo#16",
        "CI red after retry",
        720,
        "exception",
        Some("red"),
    );
    stopped.handoff = handoff(
        "The fix is still red after one retry.",
        "the odd VAT rates are the only failing case",
        "Retry the fix with the error text, or drop the bug.",
    );
    stopped.handoff_step = Some("fix".into());
    // A design pull request whose next step has not started yet.
    let designing = pr(
        PrKind::Feature,
        29,
        "demo F22",
        "board chat",
        120,
        "intent-ok",
        None,
    );
    prs::build(&[queued, shaped, fixing, stopped, designing])
}

/// The cost pane's input, as the click dummy's data tab shows it (2026-12-24 drawing). The
/// figures are fake: today's kinds add up to the 0.95 pu of the runs-tab line.
pub fn cost_input() -> CostInput {
    // (id, time, step, task, tokens, pu, wall seconds, status, exit reason, handoff)
    type Spec = (
        i64,
        &'static str,
        &'static str,
        (&'static str, &'static str),
        Option<i64>,
        Option<f64>,
        Option<f64>,
        &'static str,
        Option<&'static str>,
        &'static str,
    );
    let t30 = |what: &'static str| ("F30", what);
    let t28 = |what: &'static str| ("F28", what);
    let specs: [Spec; 8] = [
        (
            35,
            "12:41",
            "cut",
            t30("percent discount line: cut"),
            Some(1_400),
            Some(0.073),
            Some(143.0),
            "succeeded",
            None,
            "Cut wrote docs/features/30/stories.toml: 2 stories.",
        ),
        (
            34,
            "12:30",
            "design",
            t30("percent discount line: arc42, ADRs"),
            Some(1_700),
            Some(0.082),
            Some(661.0),
            "succeeded",
            None,
            "",
        ),
        (
            33,
            "12:26",
            "shape",
            t30("percent discount line: shape"),
            Some(2_600),
            Some(0.192),
            Some(166.0),
            "succeeded",
            None,
            "",
        ),
        (
            32,
            "12:21",
            "cut",
            t28("gift wrapping fee: cut"),
            Some(500),
            Some(0.057),
            Some(16.0),
            "succeeded",
            None,
            "",
        ),
        (
            31,
            "12:20",
            "design",
            t28("gift wrapping fee: arc42, ADRs"),
            Some(600),
            Some(0.071),
            Some(25.0),
            "succeeded",
            None,
            "",
        ),
        (
            30,
            "12:19",
            "shape",
            t28("gift wrapping fee: shape"),
            Some(600),
            Some(0.062),
            Some(18.0),
            "succeeded",
            None,
            "",
        ),
        (
            28,
            "12:11",
            "shape",
            t28("gift wrapping fee: shape"),
            None,
            None,
            None,
            "failed",
            Some("lost"),
            "",
        ),
        (
            27,
            "12:09",
            "shape",
            t28("gift wrapping fee: shape"),
            Some(0),
            Some(0.0),
            Some(101.0),
            "failed",
            Some("agent-error"),
            "",
        ),
    ];
    let runs = specs
        .into_iter()
        .map(
            |(id, time, step, task, tokens, pu, wall, status, reason, handoff)| RunInput {
                id,
                started: time.into(),
                step: step.into(),
                reference: Some(task.0.into()),
                title: task.1.into(),
                tokens_in: tokens.map(|t| t / 100),
                tokens_out: tokens.map(|t| t / 10),
                cache_read: tokens.map(|t| t - t / 100 - t / 10 - t / 20),
                cache_write: tokens.map(|t| t / 20),
                plan_usage: pu,
                wall_s: wall,
                status: status.into(),
                exit_reason: reason.map(Into::into),
                model: tokens.map(|_| "Sonnet · medium".into()),
                has_transcript: tokens.is_some(),
                handoff: handoff.into(),
                cli: None,
                cost_usd: None,
                cost_estimated: false,
            },
        )
        .collect();
    CostInput {
        today_pu: 0.95,
        month_pu: 10.3,
        all_pu: 0.84,
        all_runs: 15,
        all_features: 4,
        planned_pu: 0.84,
        planned_features: 4,
        running_pu: 0.07,
        window: PlanWindow::read(0.95, 2.5, 38.0, Some("16:00".into())),
        agents: vec![],
        ci: Some(CiToday {
            minutes: 27,
            free_per_month: 2000,
            sample: true,
        }),
        extra_kinds: [
            (
                "CI",
                "GitHub Actions minutes, all PRs (sample)",
                9,
                "27 min",
                0.0,
            ),
            (
                "merge queue",
                "daemon code; its CI reruns are in CI",
                2,
                "0 tok",
                0.0,
            ),
            (
                "sessions",
                "board chat and orchestrator (sample)",
                2,
                "1.2M tok",
                0.41,
            ),
        ]
        .into_iter()
        .map(|(kind, what, count, usage, pu)| ExtraKind {
            kind: kind.into(),
            what: what.into(),
            count,
            usage: usage.into(),
            pu,
            sample: true,
        })
        .collect(),
        kinds: [
            ("shape", 4, 3_200, 0.254),
            ("design", 2, 2_300, 0.153),
            ("cut", 2, 2_000, 0.130),
        ]
        .into_iter()
        .map(|(step, count, tokens, pu)| KindInput {
            step: step.into(),
            count,
            tokens,
            pu,
        })
        .collect(),
        runs,
    }
}

/// The cost pane with fake data.
pub fn cost() -> CostView {
    cost::build(cost_input())
}

/// The DB pane with fake data, as the drawing shows it.
pub fn db() -> DbView {
    let table = |name: &str, rows, detail: &str| TableRow {
        name: name.into(),
        rows,
        detail: detail.into(),
    };
    dbpane::build(DbInput {
        name: "b42".into(),
        host: "localhost:5442".into(),
        migration: Some((19, String::new())),
        size_bytes: 761 * 1024 * 1024,
        heartbeat_age: Some(2.0),
        running: vec![],
        stuck: vec![],
        old_items: vec![],
        failed: vec![(31, "conflict with main".into())],
        reruns: vec![("demo F28".into(), "shape".into(), 3)],
        id_blocks: vec![("StR".into(), 4), ("SYS".into(), 4), ("ADR".into(), 4)],
        tables: vec![
            table("features", 4, "planned 4"),
            table("bugs", 0, "none since reset"),
            table("step_runs", 15, "ok 12 · failed 3"),
            table("inbox_items", 11, "open 0 · intent 8"),
            table("queue_entries", 5, "merged 4 · failed 1"),
            table("stories", 10, "planned 10"),
            table("feature_ids", 12, "reserved blocks"),
            table("decision_items", 0, "bureau42 not registered"),
            table("repos", 1, "demo"),
        ],
        connections: b42_store::connections::Connections {
            max: 100,
            holders: vec![("b42d".into(), 10), ("b42 db".into(), 1)],
        },
    })
}
