//! Fixed fake data for `b42 board --demo`.

use crate::model::*;

pub fn view() -> BoardView {
    BoardView {
        needs_you: vec![
            NeedsYou {
                subject: "demo#21".into(),
                kind: "intent".into(),
                title: "T1: feature \"gift wrapping\": approve the intent?".into(),
                options: vec!["approve".into(), "send back".into(), "drop".into()],
            },
            NeedsYou {
                subject: "demo#16".into(),
                kind: "exception".into(),
                title: "CI red after retry".into(),
                options: vec!["retry".into(), "drop".into()],
            },
        ],
        running: vec![
            Running {
                subject: "demo#17".into(),
                phase: "fixing".into(),
                state: RunState::Active,
                run_id: Some(34),
                elapsed_secs: Some(41),
                cost_pu: Some(0.02),
                note: String::new(),
            },
            Running {
                subject: "demo#21".into(),
                phase: "Shape".into(),
                state: RunState::Active,
                run_id: Some(35),
                elapsed_secs: Some(95),
                cost_pu: Some(0.05),
                note: "feature".into(),
            },
            Running {
                subject: "demo#18".into(),
                phase: "red".into(),
                state: RunState::Waiting,
                run_id: None,
                elapsed_secs: None,
                cost_pu: None,
                note: "waiting for CI on 5b6f9a5".into(),
            },
            Running {
                subject: "queue".into(),
                phase: "PR #19".into(),
                state: RunState::Waiting,
                run_id: None,
                elapsed_secs: None,
                cost_pu: None,
                note: "CI on main".into(),
            },
        ],
        shipped_today: vec![
            Shipped {
                subject: "demo#10".into(),
                title: "rounding of exact halves".into(),
                minutes: 3.5,
                pr: 11,
                commit: "5dc864b".into(),
            },
            Shipped {
                subject: "demo#12".into(),
                title: "discount loses a cent".into(),
                minutes: 3.0,
                pr: 13,
                commit: "aebd86f".into(),
            },
            Shipped {
                subject: "demo#14".into(),
                title: "odd VAT rates rounded".into(),
                minutes: 3.0,
                pr: 15,
                commit: "b25bcb1".into(),
            },
        ],
        shipped_cost_pu: 0.22,
        daemon: DaemonStatus {
            alive: true,
            last_pass: "08:29:40".into(),
            last_result: "ok".into(),
        },
    }
}
