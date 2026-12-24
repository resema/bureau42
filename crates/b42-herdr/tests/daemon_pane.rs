//! SYS-33: the daemon has its own `daemon` pane on the `runs` tab, and the pane that ran it on
//! the board tab becomes the `prs` pane. No real herdr: a fake script answers (see `common`).

mod common;

use b42_herdr::instance::{UpOpts, UpReport, up_in};
use b42_herdr::layout::{self, Migration, Opts};
use b42_herdr::panes::{self, Pane};
use common::*;
use std::path::{Path, PathBuf};

fn opts() -> Opts {
    Opts {
        b42: PathBuf::from("/bin/b42"),
        repo: PathBuf::from("/src/bureau42"),
    }
}

fn up_opts() -> UpOpts {
    UpOpts {
        b42d: PathBuf::from("/bin/b42d"),
        b42: PathBuf::from("/bin/b42"),
        bin_dir: None,
        database_url: None,
        home: PathBuf::from("/home/b42"),
    }
}

fn tail(f: &Fake) -> Vec<String> {
    f.calls()
        .iter()
        .map(|c| c.split(" :: ").nth(1).unwrap().to_owned())
        .collect()
}

fn pane(id: &str, label: Option<&str>, tab: &str) -> Pane {
    Pane {
        id: id.into(),
        label: label.map(Into::into),
        tab_id: Some(tab.into()),
    }
}

/// `pane list` JSON for rows of (id, label, tab).
fn panes_json(rows: &[(&str, Option<&str>, &str)]) -> String {
    let p: Vec<String> = rows
        .iter()
        .map(|(id, label, tab)| match label {
            Some(l) => format!(r#"{{"pane_id":"{id}","label":"{l}","tab_id":"{tab}"}}"#),
            None => format!(r#"{{"pane_id":"{id}","tab_id":"{tab}"}}"#),
        })
        .collect();
    format!(r#"{{"result":{{"panes":[{}]}}}}"#, p.join(","))
}

/// What herdr says runs in `pane`: both forms, as the layout code reads `cmdline` or `argv` and
/// the daemon check reads `argv`.
fn proc(root: &Path, pane: &str, cmdline: &str) {
    let argv: Vec<String> = cmdline.split(' ').map(|w| format!("\"{w}\"")).collect();
    std::fs::write(
        root.join(format!("proc-{pane}.json")),
        format!(
            r#"{{"result":{{"process_info":{{"foreground_processes":[{{"cmdline":"{cmdline}","argv":[{}]}}]}}}}}}"#,
            argv.join(",")
        ),
    )
    .unwrap();
}

/// The board panes of an up-to-date workspace, each running its program.
const BOARD: [(&str, &str); 5] = [
    ("board", "w2:p1"),
    ("inbox", "w2:p5"),
    ("chat", "w2:p2"),
    ("steps", "w2:p3"),
    ("plan", "w2:p6"),
];

fn board_rows() -> Vec<(&'static str, Option<&'static str>, &'static str)> {
    BOARD
        .iter()
        .map(|(l, id)| (*id, Some(*l), "w2:t1"))
        .collect()
}

const TABS_BOARD_PLAN: &str = r#"{"result":{"tabs":[{"label":"board","number":1,"tab_id":"w2:t1","workspace_id":"w2"},{"label":"plan","number":3,"tab_id":"w2:t3","workspace_id":"w2"},{"label":"data","number":4,"tab_id":"w2:t4","workspace_id":"w2"}]}}"#;

// ---- the plan: pure

#[test]
fn sys33_plan_a_board_with_the_old_daemon_pane_replaces_it_below_the_steps_panel() {
    let mut panes = vec![
        pane("w2:p4", Some("b42d"), "w2:t1"),
        pane("w2:p1", Some("board"), "w2:t1"),
        pane("w2:p2", Some("chat"), "w2:t1"),
        pane("w2:p3", Some("steps"), "w2:t1"),
    ];
    assert_eq!(
        layout::plan_migration(&panes),
        Migration::Replace {
            legacy: "w2:p4".into(),
            below: Some("w2:p3".into())
        }
    );
    // Without the steps panel the chat, then the board panel, take its place.
    panes.remove(3);
    assert_eq!(
        layout::plan_migration(&panes),
        Migration::Replace {
            legacy: "w2:p4".into(),
            below: Some("w2:p2".into())
        }
    );
}

#[test]
fn sys33_plan_nothing_to_move_close_only_or_build_the_board() {
    let board = pane("w2:p1", Some("board"), "w2:t1");
    let steps = pane("w2:p3", Some("steps"), "w2:t1");
    let legacy = pane("w2:p4", Some("b42d"), "w2:t1");
    let prs = pane("w2:p7", Some("prs"), "w2:t1");
    // Up to date: no old pane.
    assert_eq!(
        layout::plan_migration(&[board.clone(), steps.clone(), prs.clone()]),
        Migration::None
    );
    // An earlier `up` made the prs pane and was cut short before the close.
    assert_eq!(
        layout::plan_migration(&[board.clone(), steps, legacy.clone(), prs]),
        Migration::Close {
            legacy: "w2:p4".into()
        }
    );
    // No board at all (a workspace from before the board): build it around the old pane.
    assert_eq!(
        layout::plan_migration(std::slice::from_ref(&legacy)),
        Migration::Build {
            legacy: "w2:p4".into()
        }
    );
    // The board without its steps, chat and ... board panel: only the old pane is closed.
    assert_eq!(
        layout::plan_migration(&[board, legacy.clone()]),
        Migration::Replace {
            legacy: "w2:p4".into(),
            below: Some("w2:p1".into())
        }
    );
    // Nothing: no old pane and no board.
    assert_eq!(layout::plan_migration(&[]), Migration::None);
}

// ---- the layout on the herdr fake

#[test]
fn sys33_up_on_an_existing_board_closes_the_old_pane_and_makes_the_prs_pane_where_it_was() {
    let root = tmp("s33-migrate");
    let mut rows = board_rows();
    rows.push(("w2:p4", Some("b42d"), "w2:t1"));
    let f = fake(&root, WORKSPACES, &panes_json(&rows), true);
    std::fs::write(root.join("tabs.json"), TABS_BOARD_PLAN).unwrap();
    for (pane, c) in [
        ("w2:p1", "/bin/b42 board"),
        ("w2:p5", "/bin/b42 inbox"),
        ("w2:p2", "claude"),
        ("w2:p3", "/bin/b42 steps"),
        ("w2:p6", "/bin/b42 plan"),
    ] {
        proc(&root, pane, c);
    }
    let done = layout::up_existing(&f.herdr, "w2", &opts()).unwrap();
    assert_eq!(done, vec!["prs"]);
    let t = tail(&f);
    let first = t.iter().position(|c| c.starts_with("pane close")).unwrap();
    assert_eq!(
        t[first..first + 5],
        [
            "pane close w2:p4",
            "pane split w2:p3 --direction down --ratio 0.6 --no-focus",
            "pane rename w1:p9 prs",
            "pane run w1:p9 '/bin/b42' prs",
            "pane list --workspace w2",
        ],
        "{t:?}"
    );
    // Nothing else was started or closed.
    assert_eq!(t.iter().filter(|c| c.starts_with("pane close")).count(), 1);
    assert!(!t.iter().any(|c| c.starts_with("tab create")), "{t:?}");
}

#[test]
fn sys33_up_on_a_workspace_without_a_board_builds_it_around_the_old_pane_then_closes_it() {
    let root = tmp("s33-build");
    let f = fake(
        &root,
        WORKSPACES,
        &panes_json(&[("w2:p4", Some("b42d"), "w2:t1")]),
        true,
    );
    let done = layout::up_existing(&f.herdr, "w2", &opts()).unwrap();
    assert_eq!(
        done,
        vec![
            "board",
            "inbox",
            "steps",
            "chat",
            "prs",
            "plan",
            "plan-chat",
            "cost",
            "db"
        ]
    );
    let t = tail(&f);
    assert_eq!(t[0], "pane list --workspace w2".to_owned(), "{t:?}");
    assert_eq!(
        t[1],
        "pane split w2:p4 --direction right --ratio 0.32 --no-focus"
    );
    assert!(t.contains(&"pane rename w1:p12 prs".to_owned()), "{t:?}");
    assert_eq!(t.iter().filter(|c| c.starts_with("pane close")).count(), 1);
    assert!(t.contains(&"pane close w2:p4".to_owned()));
}

// ---- the daemon pane on the runs tab

#[test]
fn sys33_the_daemon_pane_is_made_on_a_new_runs_tab_and_found_again_by_its_label() {
    let root = tmp("s33-daemon-new");
    let f = fake(&root, WORKSPACES, &panes_json(&board_rows()), true);
    std::fs::write(
        root.join("after-create-panes.json"),
        panes_json(&[("w2:p1", Some("board"), "w2:t1"), ("w2:p20", None, "w2:t2")]),
    )
    .unwrap();
    std::fs::write(root.join("after-create-tabs.json"), TABS_WITH_RUNS).unwrap();
    let (id, made) = panes::ensure_daemon_pane(&f.herdr, "w2").unwrap();
    assert_eq!((id.as_str(), made), ("w2:p20", true));
    assert_eq!(
        tail(&f),
        [
            "pane list --workspace w2",
            "tab list",
            "tab create --workspace w2 --label runs --no-focus",
            "pane list --workspace w2",
            "pane rename w2:p20 daemon",
        ]
    );

    // Found by label: no tab, no pane is made.
    let root = tmp("s33-daemon-found");
    let f = fake(
        &root,
        WORKSPACES,
        &panes_json(&[("w2:p20", Some("daemon"), "w2:t2")]),
        true,
    );
    let (id, made) = panes::ensure_daemon_pane(&f.herdr, "w2").unwrap();
    assert_eq!((id.as_str(), made), ("w2:p20", false));
    assert_eq!(tail(&f), ["pane list --workspace w2"]);
}

#[test]
fn sys33_on_a_runs_tab_with_only_run_panes_the_daemon_pane_splits_off_below_the_first() {
    let root = tmp("s33-daemon-runs");
    let f = fake(
        &root,
        WORKSPACES,
        &panes_json(&[
            ("w2:p1", Some("board"), "w2:t1"),
            ("w2:p20", Some("run-4"), "w2:t2"),
            ("w2:p21", Some("run-5"), "w2:t2"),
        ]),
        true,
    );
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    let (id, made) = panes::ensure_daemon_pane(&f.herdr, "w2").unwrap();
    assert_eq!((id.as_str(), made), ("w1:p9", true));
    let t = tail(&f);
    assert!(
        t.contains(&"pane split w2:p20 --direction down --ratio 0.8 --no-focus".to_owned()),
        "{t:?}"
    );
    assert!(t.contains(&"pane rename w1:p9 daemon".to_owned()));
    assert!(!t.iter().any(|c| c.starts_with("tab create")));
}

#[test]
fn sys33_the_first_run_pane_splits_the_daemon_pane_instead_of_taking_it() {
    let root = tmp("s33-first-run");
    let f = fake(
        &root,
        WORKSPACES,
        &panes_json(&[
            ("w2:p1", Some("board"), "w2:t1"),
            ("w2:p20", Some("daemon"), "w2:t2"),
        ]),
        true,
    );
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    let opened = panes::ensure_run_panes(&f.herdr, &[5], &[], Path::new("/bin/b42")).unwrap();
    assert_eq!(opened, vec![5]);
    let t = tail(&f);
    assert!(
        t.contains(&"pane split w2:p20 --direction down --ratio 0.2 --no-focus".to_owned()),
        "{t:?}"
    );
    assert!(t.contains(&"pane rename w1:p9 run-5".to_owned()), "{t:?}");
    assert!(
        !t.iter().any(|c| c.starts_with("pane rename w2:p20")),
        "the daemon pane keeps its label: {t:?}"
    );
}

// ---- `b42 up`

fn up_world(name: &str, legacy_runs_daemon: bool) -> (Fake, PathBuf) {
    let root = tmp(name);
    let mut rows = board_rows();
    rows.push(("w2:p4", Some("b42d"), "w2:t1"));
    let f = fake(&root, WORKSPACES, &panes_json(&rows), true);
    std::fs::write(root.join("tabs.json"), TABS_BOARD_PLAN).unwrap();
    for (pane, c) in [
        ("w2:p1", "/bin/b42 board"),
        ("w2:p5", "/bin/b42 inbox"),
        ("w2:p2", "claude"),
        ("w2:p3", "/bin/b42 steps"),
        ("w2:p6", "/bin/b42 plan"),
    ] {
        proc(&root, pane, c);
    }
    // The fake's pane list does not change when a pane is closed: it still shows the old pane.
    // A closed pane is gone in herdr; here what runs in it says whether the close took.
    proc(
        &root,
        "w2:p4",
        if legacy_runs_daemon {
            "/x/b42d"
        } else {
            "/bin/sh"
        },
    );
    std::fs::write(
        root.join("after-create-panes.json"),
        panes_json(&[("w2:p4", Some("b42d"), "w2:t1"), ("w2:p20", None, "w2:t2")]),
    )
    .unwrap();
    std::fs::write(root.join("after-create-tabs.json"), TABS_WITH_RUNS).unwrap();
    (f, root)
}

#[test]
fn sys33_up_moves_the_daemon_to_the_runs_tab_and_starts_it_there() {
    let (f, _root) = up_world("s33-up-move", false);
    let mut r = UpReport::default();
    up_in(&f.herdr, "w2", &up_opts(), "'/bin/b42d'", &mut r).unwrap();
    let t = tail(&f);
    // The old pane is closed, `prs` takes its place, the daemon starts in the `daemon` pane.
    assert!(t.contains(&"pane close w2:p4".to_owned()), "{t:?}");
    assert!(t.contains(&"pane rename w1:p9 prs".to_owned()), "{t:?}");
    assert!(
        t.contains(&"tab create --workspace w2 --label runs --no-focus".to_owned()),
        "{t:?}"
    );
    let close = t.iter().position(|c| c == "pane close w2:p4").unwrap();
    let start = t
        .iter()
        .position(|c| c == "pane run w2:p20 '/bin/b42d'")
        .unwrap_or_else(|| panic!("{t:?}"));
    assert!(
        close < start,
        "the old daemon is stopped before the new one starts"
    );
    assert!(r.daemon_started);
    assert_eq!(r.layout, vec!["prs"]);
}

#[test]
fn sys33_up_never_starts_a_second_daemon_while_the_old_pane_still_runs_one() {
    let (f, _root) = up_world("s33-up-keep", true);
    let mut r = UpReport::default();
    up_in(&f.herdr, "w2", &up_opts(), "'/bin/b42d'", &mut r).unwrap();
    let t = tail(&f);
    assert!(
        !t.iter().any(|c| c.contains("'/bin/b42d'")),
        "no second daemon: {t:?}"
    );
    assert!(!r.daemon_started);
}

#[test]
fn sys33_up_restarts_the_daemon_in_its_pane_when_a_herdr_restart_left_a_plain_shell() {
    let root = tmp("s33-up-restart");
    let mut rows = board_rows();
    rows.push(("w2:p7", Some("prs"), "w2:t1"));
    rows.push(("w2:p20", Some("daemon"), "w2:t2"));
    let f = fake(&root, WORKSPACES, &panes_json(&rows), true);
    std::fs::write(root.join("tabs.json"), TABS_BOARD_PLAN).unwrap();
    for (pane, c) in [
        ("w2:p1", "/bin/b42 board"),
        ("w2:p5", "/bin/b42 inbox"),
        ("w2:p2", "claude"),
        ("w2:p3", "/bin/b42 steps"),
        ("w2:p7", "/bin/b42 prs"),
        ("w2:p6", "/bin/b42 plan"),
        ("w2:p20", "/bin/sh"),
    ] {
        proc(&root, pane, c);
    }
    let mut r = UpReport::default();
    up_in(&f.herdr, "w2", &up_opts(), "'/bin/b42d'", &mut r).unwrap();
    let t = tail(&f);
    assert!(
        t.contains(&"pane run w2:p20 '/bin/b42d'".to_owned()),
        "{t:?}"
    );
    assert!(!t.iter().any(|c| c.starts_with("pane close")));
    assert!(!t.iter().any(|c| c.starts_with("tab create")));
    assert!(r.daemon_started && r.layout.is_empty());
    // And when it runs there already, nothing is typed.
    proc(&root, "w2:p20", "/x/b42d");
    let before = f.calls().len();
    let mut r = UpReport::default();
    up_in(&f.herdr, "w2", &up_opts(), "'/bin/b42d'", &mut r).unwrap();
    assert!(!r.daemon_started);
    assert!(!f.calls()[before..].iter().any(|c| c.contains("pane run")));
}
