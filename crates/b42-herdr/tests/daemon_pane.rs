//! SYS-33, SYS-46: the daemon has its own `daemon` pane in the strip along the bottom of the
//! `runs` tab, and the pane that ran it on
//! the board tab becomes the `prs` pane. No real herdr: a fake script answers (see `common`).

mod common;

use b42_herdr::instance::{UpOpts, UpReport, up_in};
use b42_herdr::layout::{self, Migration, Opts};
use b42_herdr::panes::{self, Pane};
use common::*;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn opts() -> Opts {
    Opts {
        b42: PathBuf::from("/bin/b42"),
        repo: PathBuf::from("/src/bureau42"),
    }
}

fn up_opts() -> UpOpts {
    UpOpts {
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
        restore_error: None,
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
const TABS_ALL: &str = r#"{"result":{"tabs":[{"label":"board","number":1,"tab_id":"w2:t1","workspace_id":"w2"},{"label":"runs","number":2,"tab_id":"w2:t2","workspace_id":"w2"},{"label":"plan","number":3,"tab_id":"w2:t3","workspace_id":"w2"},{"label":"data","number":4,"tab_id":"w2:t4","workspace_id":"w2"}]}}"#;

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
            "roadmap",
            "plan-selected",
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

// ---- the strip on the runs tab (SYS-46): the plan, pure

fn on_tab(rows: &[(&str, Option<&str>)]) -> Vec<Pane> {
    rows.iter().map(|(id, l)| pane(id, *l, "w2:t2")).collect()
}

#[test]
fn sys46_strip_keep_is_the_columns_share_of_itself_and_the_columns_after_it() {
    // daemon 50 / cli 50: the daemon keeps half.
    assert_eq!(panes::strip_keep(&panes::STRIP, 0), 0.5);
    // A third column (a test-only list) shifts the later shares.
    let cols = |shares: [u32; 3]| {
        shares.map(|share| panes::Column {
            label: "x",
            share,
            start: panes::Start::Caller,
        })
    };
    let three = cols([50, 30, 20]);
    assert_eq!(panes::strip_keep(&three, 0), 0.5);
    assert_eq!(panes::strip_keep(&three, 1), 0.6);
}

#[test]
fn sys46_plan_a_whole_strip_is_ready_whatever_run_panes_there_are() {
    let p = on_tab(&[
        ("w2:p1", Some("runs")),
        ("w2:p2", Some("run-4")),
        ("w2:p3", Some("daemon")),
        ("w2:p4", Some("cli")),
    ]);
    assert_eq!(panes::plan_strip(&p), panes::StripPlan::Ready);
}

#[test]
fn sys46_plan_a_strip_without_some_columns_adds_them_beside_the_ones_there() {
    let s = |x: &str| Some(x.to_owned());
    let p = on_tab(&[("w2:p1", Some("runs")), ("w2:p3", Some("daemon"))]);
    assert_eq!(
        panes::plan_strip(&p),
        panes::StripPlan::AddColumns {
            have: vec![s("w2:p3"), None]
        }
    );
}

#[test]
fn sys46_plan_a_tab_built_the_old_way_keeps_the_daemon_pane_and_closes_the_rest() {
    // Daemon on top, run panes below.
    let top = on_tab(&[
        ("w2:p20", Some("daemon")),
        ("w2:p21", Some("run-4")),
        ("w2:p22", Some("run-5")),
    ]);
    let want = panes::StripPlan::Rebuild {
        seed: panes::Seed::Daemon("w2:p20".into()),
        close: vec!["w2:p21".into(), "w2:p22".into()],
    };
    assert_eq!(panes::plan_strip(&top), want);
    // Daemon at the bottom (an even older tab): the same plan, the order does not matter.
    let bottom = on_tab(&[
        ("w2:p21", Some("run-4")),
        ("w2:p22", Some("run-5")),
        ("w2:p20", Some("daemon")),
    ]);
    assert_eq!(panes::plan_strip(&bottom), want);
    // Only the daemon: nothing to close.
    assert_eq!(
        panes::plan_strip(&on_tab(&[("w2:p20", Some("daemon"))])),
        panes::StripPlan::Rebuild {
            seed: panes::Seed::Daemon("w2:p20".into()),
            close: vec![]
        }
    );
}

#[test]
fn sys46_plan_a_half_strip_with_a_hole_is_rebuilt_and_the_daemon_still_lives() {
    // `runs` and `cli` but no daemon pane: nothing alive to keep, a new pane is split off.
    let p = on_tab(&[("w2:p1", Some("runs")), ("w2:p4", Some("cli"))]);
    assert_eq!(
        panes::plan_strip(&p),
        panes::StripPlan::Rebuild {
            seed: panes::Seed::SplitOff("w2:p1".into()),
            close: vec!["w2:p1".into(), "w2:p4".into()]
        }
    );
    // The daemon and `cli` but no `runs` pane: the daemon is kept, `cli` goes with the rest.
    let p = on_tab(&[("w2:p3", Some("daemon")), ("w2:p4", Some("cli"))]);
    assert_eq!(
        panes::plan_strip(&p),
        panes::StripPlan::Rebuild {
            seed: panes::Seed::Daemon("w2:p3".into()),
            close: vec!["w2:p4".into()]
        }
    );
}

#[test]
fn sys46_plan_a_new_tab_uses_its_own_pane_and_only_run_panes_get_a_new_one() {
    assert_eq!(
        panes::plan_strip(&on_tab(&[("w2:p20", None)])),
        panes::StripPlan::Rebuild {
            seed: panes::Seed::Own("w2:p20".into()),
            close: vec![]
        }
    );
    // No daemon and run panes only: a fresh pane is split off, the run panes close.
    let p = on_tab(&[("w2:p20", Some("run-4")), ("w2:p21", Some("run-5"))]);
    assert_eq!(
        panes::plan_strip(&p),
        panes::StripPlan::Rebuild {
            seed: panes::Seed::SplitOff("w2:p20".into()),
            close: vec!["w2:p20".into(), "w2:p21".into()]
        }
    );
}

#[test]
fn sys46_the_commands_of_the_strip() {
    let o = strip_opts();
    assert_eq!(
        panes::cli_command(Path::new("/src/my repo"), Path::new("/bin/zsh")),
        "cd '/src/my repo' && exec '/bin/zsh' -l"
    );
    assert_eq!(panes::column_command(&panes::STRIP[0], &o), None);
    assert_eq!(
        panes::column_command(&panes::STRIP[1], &o).as_deref(),
        Some("cd '/src/bureau42' && exec '/bin/zsh' -l")
    );
    let b42 = panes::Column {
        label: "x",
        share: 1,
        start: panes::Start::B42("cost --line"),
    };
    assert_eq!(
        panes::column_command(&b42, &o).as_deref(),
        Some("'/bin/b42' cost --line")
    );
    assert!(panes::hint_command().contains("exec tail -f /dev/null"));
    for (argv, plain) in [
        ("/bin/sh", true),
        ("-sh", true),
        ("/bin/zsh", false),
        ("vim x", false),
        ("/bin/sh -l", true),
        ("/bin/sh deploy.sh", false),
    ] {
        let argv: Vec<String> = argv.split(' ').map(Into::into).collect();
        assert_eq!(panes::is_plain_shell(&argv), plain, "{argv:?}");
    }
}

// ---- the strip on the herdr fake

fn strip_opts() -> panes::StripOpts {
    panes::StripOpts {
        b42: PathBuf::from("/bin/b42"),
        repo: PathBuf::from("/src/bureau42"),
        shell: PathBuf::from("/bin/zsh"),
    }
}

const CLI_CMD: &str = "pane run w1:p10 cd '/src/bureau42' && exec '/bin/zsh' -l";

fn hint_run(pane: &str) -> String {
    format!("pane run {pane} {}", panes::hint_command())
}

#[test]
fn sys46_a_new_runs_tab_gets_the_runs_pane_on_top_and_the_daemon_and_cli_columns_below() {
    let root = tmp("s46-fresh");
    let f = fake(&root, WORKSPACES, &panes_json(&board_rows()), true);
    std::fs::write(
        root.join("after-create-panes.json"),
        panes_json(&[("w2:p1", Some("board"), "w2:t1"), ("w2:p20", None, "w2:t2")]),
    )
    .unwrap();
    std::fs::write(root.join("after-create-tabs.json"), TABS_WITH_RUNS).unwrap();
    let (id, made) = panes::ensure_strip(&f.herdr, "w2", &strip_opts()).unwrap();
    // The new pane below the tab's own one (20 %) is the daemon's; `cli` splits it to the right.
    assert_eq!((id.as_str(), made), ("w1:p9", true));
    assert_eq!(
        tail(&f),
        [
            "pane list --workspace w2".to_owned(),
            "tab list".to_owned(),
            "tab create --workspace w2 --label runs --no-focus".to_owned(),
            "pane list --workspace w2".to_owned(),
            "pane rename w2:p20 runs".to_owned(),
            hint_run("w2:p20"),
            "pane split w2:p20 --direction down --ratio 0.8 --no-focus".to_owned(),
            "pane rename w1:p9 daemon".to_owned(),
            "pane split w1:p9 --direction right --ratio 0.5 --cwd /src/bureau42 --no-focus"
                .to_owned(),
            "pane rename w1:p10 cli".to_owned(),
            CLI_CMD.to_owned(),
        ]
    );
}

#[test]
fn sys46_a_whole_strip_is_found_by_its_labels_and_nothing_is_changed() {
    let root = tmp("s46-ready");
    let f = fake(
        &root,
        WORKSPACES,
        &panes_json(&[
            ("w2:p1", Some("board"), "w2:t1"),
            ("w2:p19", Some("runs"), "w2:t2"),
            ("w2:p20", Some("daemon"), "w2:t2"),
            ("w2:p21", Some("cli"), "w2:t2"),
            ("w2:p22", Some("run-4"), "w2:t2"),
        ]),
        true,
    );
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    let (id, made) = panes::ensure_strip(&f.herdr, "w2", &strip_opts()).unwrap();
    assert_eq!((id.as_str(), made), ("w2:p20", false));
    assert_eq!(tail(&f), ["pane list --workspace w2", "tab list"]);
}

#[test]
fn sys46_a_leftover_cost_line_pane_is_closed() {
    let root = tmp("s46-cost-line-gone");
    let f = fake(
        &root,
        WORKSPACES,
        &panes_json(&[
            ("w2:p19", Some("runs"), "w2:t2"),
            ("w2:p20", Some("daemon"), "w2:t2"),
            ("w2:p23", Some("cost-line"), "w2:t2"),
            ("w2:p21", Some("cli"), "w2:t2"),
        ]),
        true,
    );
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    let (id, made) = panes::ensure_strip(&f.herdr, "w2", &strip_opts()).unwrap();
    assert_eq!((id.as_str(), made), ("w2:p20", false));
    assert_eq!(
        tail(&f),
        ["pane list --workspace w2", "tab list", "pane close w2:p23"]
    );
}

#[test]
fn sys46_a_strip_with_only_the_daemon_adds_cli_beside_it() {
    let root = tmp("s46-add");
    let f = fake(
        &root,
        WORKSPACES,
        &panes_json(&[
            ("w2:p19", Some("runs"), "w2:t2"),
            ("w2:p20", Some("daemon"), "w2:t2"),
        ]),
        true,
    );
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    let (id, made) = panes::ensure_strip(&f.herdr, "w2", &strip_opts()).unwrap();
    assert_eq!((id.as_str(), made), ("w2:p20", false));
    assert_eq!(
        tail(&f)[2..],
        [
            "pane split w2:p20 --direction right --ratio 0.5 --cwd /src/bureau42 --no-focus",
            "pane rename w1:p9 cli",
            "pane run w1:p9 cd '/src/bureau42' && exec '/bin/zsh' -l",
        ]
    );
}

#[test]
fn sys46_an_old_runs_tab_moves_its_live_daemon_pane_to_the_bottom_strip() {
    let root = tmp("s46-migrate");
    // The old way: the daemon pane on top, two run panes below.
    let f = fake(
        &root,
        WORKSPACES,
        &panes_json(&[
            ("w2:p1", Some("board"), "w2:t1"),
            ("w2:p20", Some("daemon"), "w2:t2"),
            ("w2:p21", Some("run-4"), "w2:t2"),
            ("w2:p22", Some("run-5"), "w2:t2"),
        ]),
        true,
    );
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    let (id, made) = panes::ensure_strip(&f.herdr, "w2", &strip_opts()).unwrap();
    // The daemon pane lives on: same pane, not made now, never closed.
    assert_eq!((id.as_str(), made), ("w2:p20", false));
    assert_eq!(
        tail(&f)[2..],
        [
            "pane close w2:p21".to_owned(),
            "pane close w2:p22".to_owned(),
            "pane split w2:p20 --direction down --ratio 0.8 --no-focus".to_owned(),
            "pane move w2:p20 --tab w2:t2 --target-pane w1:p9 --split down --ratio 0.8 --no-focus"
                .to_owned(),
            "pane rename w1:p9 runs".to_owned(),
            hint_run("w1:p9"),
            "pane split w2:p20 --direction right --ratio 0.5 --cwd /src/bureau42 --no-focus"
                .to_owned(),
            "pane rename w1:p10 cli".to_owned(),
            CLI_CMD.to_owned(),
        ]
    );
}

#[test]
fn sys46_when_herdr_cannot_move_the_daemon_pane_it_is_closed_and_made_again() {
    let root = tmp("s46-nomove");
    let f = fake(
        &root,
        WORKSPACES,
        &panes_json(&[("w2:p20", Some("daemon"), "w2:t2")]),
        true,
    );
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    std::fs::write(root.join("move-fails"), "").unwrap();
    let (id, made) = panes::ensure_strip(&f.herdr, "w2", &strip_opts()).unwrap();
    // The new pane is the daemon's; the caller starts the daemon in it.
    assert!(made);
    let t = tail(&f);
    assert!(t.contains(&"pane close w2:p20".to_owned()), "{t:?}");
    assert!(t.contains(&"pane rename w1:p9 runs".to_owned()), "{t:?}");
    assert_eq!(id, "w1:p10", "{t:?}");
    assert!(t.contains(&"pane rename w1:p10 daemon".to_owned()), "{t:?}");
    assert!(t.contains(&"pane rename w1:p11 cli".to_owned()), "{t:?}");
}

#[test]
fn sys46_a_tab_with_run_panes_only_gets_a_fresh_pane_and_the_run_panes_close() {
    let root = tmp("s46-runs-only");
    let f = fake(
        &root,
        WORKSPACES,
        &panes_json(&[
            ("w2:p20", Some("run-4"), "w2:t2"),
            ("w2:p21", Some("run-5"), "w2:t2"),
        ]),
        true,
    );
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    let (_, made) = panes::ensure_strip(&f.herdr, "w2", &strip_opts()).unwrap();
    assert!(made);
    assert_eq!(
        tail(&f)[2..6],
        [
            "pane split w2:p20 --direction right --ratio 0.5 --no-focus",
            "pane close w2:p20",
            "pane close w2:p21",
            "pane rename w1:p9 runs",
        ]
    );
}

#[test]
fn sys46_a_herdr_restart_types_the_hint_and_the_shell_into_plain_shells_only() {
    let root = tmp("s46-restart");
    let rows = [
        ("w2:p19", Some("runs"), "w2:t2"),
        ("w2:p20", Some("daemon"), "w2:t2"),
        ("w2:p21", Some("cli"), "w2:t2"),
    ];
    let f = fake(&root, WORKSPACES, &panes_json(&rows), true);
    let list = panes::list_panes(&f.herdr, "w2").unwrap();
    // Both came back as `sh`.
    proc(&root, "w2:p19", "/bin/sh");
    proc(&root, "w2:p21", "/bin/sh");
    let done = panes::restart_strip(&f.herdr, &list, &strip_opts()).unwrap();
    assert_eq!(done, ["runs", "cli"]);
    let t = tail(&f);
    assert!(t.contains(&hint_run("w2:p19")), "{t:?}");
    assert!(
        t.contains(&"pane run w2:p21 cd '/src/bureau42' && exec '/bin/zsh' -l".to_owned()),
        "{t:?}"
    );
    assert!(
        !t.iter().any(|c| c.contains("w2:p20 ")),
        "the daemon is the caller's: {t:?}"
    );
    // The owner is in vim in `cli`, and the hint still waits: nothing is typed.
    proc(&root, "w2:p19", "/usr/bin/tail -f /dev/null");
    proc(&root, "w2:p21", "vim notes");
    let before = f.calls().len();
    assert!(
        panes::restart_strip(&f.herdr, &list, &strip_opts())
            .unwrap()
            .is_empty()
    );
    assert!(!f.calls()[before..].iter().any(|c| c.contains("pane run")));
    // herdr cannot say (no process info): nothing is typed either.
    std::fs::remove_file(root.join("proc-w2:p21.json")).unwrap();
    std::fs::remove_file(root.join("proc-w2:p19.json")).unwrap();
    assert!(
        panes::restart_strip(&f.herdr, &list, &strip_opts())
            .unwrap()
            .is_empty()
    );
    // The owner's shell is `sh`: `cli` is left alone, it cannot be told from the owner's.
    proc(&root, "w2:p21", "/bin/sh");
    let mut o = strip_opts();
    o.shell = PathBuf::from("/bin/sh");
    assert!(
        panes::restart_strip(&f.herdr, &list, &o)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn sys46_the_first_run_pane_splits_the_runs_pane_and_leaves_the_strip_alone() {
    let root = tmp("s46-first-run");
    let f = fake(
        &root,
        WORKSPACES,
        &panes_json(&[
            ("w2:p1", Some("board"), "w2:t1"),
            ("w2:p19", Some("runs"), "w2:t2"),
            ("w2:p20", Some("daemon"), "w2:t2"),
            ("w2:p21", Some("cli"), "w2:t2"),
        ]),
        true,
    );
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    let opened = panes::ensure_run_panes(&f.herdr, &[5], &[], Path::new("/bin/b42")).unwrap();
    assert_eq!(opened, vec![5]);
    let t = tail(&f);
    assert!(
        t.contains(&"pane split w2:p19 --direction down --ratio 0.1 --no-focus".to_owned()),
        "{t:?}"
    );
    assert!(t.contains(&"pane rename w1:p9 run-5".to_owned()), "{t:?}");
    assert!(
        !t.iter()
            .any(|c| c.starts_with("pane rename w2:") || c.starts_with("pane split w2:p2")),
        "the runs pane and the strip keep their labels and size: {t:?}"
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
    // The old pane is closed, `prs` takes its place, the daemon starts in the `daemon` pane of the
    // new strip (the tab's own pane is the `runs` pane, the daemon is split off below it).
    assert!(t.contains(&"pane close w2:p4".to_owned()), "{t:?}");
    assert!(t.contains(&"pane rename w1:p9 prs".to_owned()), "{t:?}");
    assert!(
        t.contains(&"tab create --workspace w2 --label runs --no-focus".to_owned()),
        "{t:?}"
    );
    let close = t.iter().position(|c| c == "pane close w2:p4").unwrap();
    let start = t
        .iter()
        .position(|c| c == "pane run w1:p10 '/bin/b42d'")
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
    rows.push(("w2:p19", Some("runs"), "w2:t2"));
    rows.push(("w2:p21", Some("cli"), "w2:t2"));
    let f = fake(&root, WORKSPACES, &panes_json(&rows), true);
    std::fs::write(root.join("tabs.json"), TABS_ALL).unwrap();
    for (pane, c) in [
        ("w2:p1", "/bin/b42 board"),
        ("w2:p5", "/bin/b42 inbox"),
        ("w2:p2", "claude"),
        ("w2:p3", "/bin/b42 steps"),
        ("w2:p7", "/bin/b42 prs"),
        ("w2:p6", "/bin/b42 plan"),
        ("w2:p20", "/bin/sh"),
        ("w2:p19", "/usr/bin/tail -f /dev/null"),
        ("w2:p21", "/bin/zsh -l"),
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

/// Bug #196: right after herdr starts, `pane process-info` fails. That is no answer, so it is not
/// "the daemon runs": `up` asks again, sees the plain shell and starts the daemon.
#[test]
fn sys33_bug196_up_starts_the_daemon_when_herdr_cannot_say_at_first_after_a_restart() {
    let root = tmp("s33-bug196");
    let mut rows = board_rows();
    rows.push(("w2:p7", Some("prs"), "w2:t1"));
    rows.push(("w2:p20", Some("daemon"), "w2:t2"));
    rows.push(("w2:p19", Some("runs"), "w2:t2"));
    rows.push(("w2:p21", Some("cli"), "w2:t2"));
    let mut f = fake(&root, WORKSPACES, &panes_json(&rows), true);
    std::fs::write(root.join("tabs.json"), TABS_ALL).unwrap();
    proc(&root, "w2:p20", "/bin/sh");
    // The first two questions about the daemon pane fail, the later ones are answered.
    let restarting = root.join("herdr-restarting");
    std::fs::write(
        &restarting,
        format!(
            r#"#!/bin/sh
if [ "$1 $2 $4" = "pane process-info w2:p20" ]; then
  n=$(cat "{root}/asked" 2>/dev/null || echo 0); echo $((n+1)) > "{root}/asked"
  if [ "$n" -lt 2 ]; then echo "not ready" >&2; exit 1; fi
fi
exec "{root}/herdr" "$@"
"#,
            root = root.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&restarting, std::fs::Permissions::from_mode(0o755)).unwrap();
    f.herdr = f.herdr.with_bin(restarting);
    let mut r = UpReport::default();
    up_in(&f.herdr, "w2", &up_opts(), "'/bin/b42d'", &mut r).unwrap();
    let t = tail(&f);
    assert!(
        t.contains(&"pane run w2:p20 '/bin/b42d'".to_owned()),
        "{t:?}"
    );
    assert!(r.daemon_started);
}

/// A workspace as herdr restores it: the board, and the strip of the `runs` tab.
fn restored(name: &str) -> (Fake, PathBuf) {
    let root = tmp(name);
    let mut rows = board_rows();
    rows.push(("w2:p7", Some("prs"), "w2:t1"));
    rows.push(("w2:p20", Some("daemon"), "w2:t2"));
    rows.push(("w2:p19", Some("runs"), "w2:t2"));
    rows.push(("w2:p21", Some("cli"), "w2:t2"));
    let mut f = fake(&root, WORKSPACES, &panes_json(&rows), true);
    f.herdr = f.herdr.with_asks(3, Duration::from_millis(10));
    std::fs::write(root.join("tabs.json"), TABS_ALL).unwrap();
    (f, root)
}

/// Bug #196: for minutes after a restart, herdr lists the restored panes but answers
/// `pane_not_found` for every call on them. `up` fails and says so, and types nothing.
#[test]
fn sys33_bug196_up_fails_naming_the_cause_when_herdr_never_answers_for_a_restored_pane() {
    let (mut f, root) = restored("s33-bug196-lasting");
    let broken = root.join("herdr-broken");
    std::fs::write(
        &broken,
        format!(
            r#"#!/bin/sh
case "$1 $2" in
  "pane process-info"|"pane read") echo "pane_not_found: pane $4 not found" >&2; exit 1 ;;
esac
exec "{root}/herdr" "$@"
"#,
            root = root.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&broken, std::fs::Permissions::from_mode(0o755)).unwrap();
    f.herdr = f.herdr.with_bin(broken);
    let mut r = UpReport::default();
    let e = up_in(&f.herdr, "w2", &up_opts(), "'/bin/b42d'", &mut r).unwrap_err();
    let e = format!("{e:#}");
    for part in ["w2:p20", "pane_not_found", "not started", "'/bin/b42d'"] {
        assert!(e.contains(part), "{part}: {e}");
    }
    assert!(!r.daemon_started);
    let t = tail(&f);
    assert!(!t.iter().any(|c| c.starts_with("pane run")), "{t:?}");
}

/// Bug #196: the old `b42d` pane that herdr cannot answer for is no silent success either.
#[test]
fn sys33_bug196_up_fails_when_herdr_never_answers_for_the_old_daemon_pane() {
    let (mut f, root) = up_world("s33-bug196-old", true);
    f.herdr = f.herdr.with_asks(3, Duration::from_millis(10));
    std::fs::remove_file(root.join("proc-w2:p4.json")).unwrap();
    let mut r = UpReport::default();
    let e = up_in(&f.herdr, "w2", &up_opts(), "'/bin/b42d'", &mut r).unwrap_err();
    assert!(format!("{e:#}").contains("w2:p4"), "{e:#}");
    let t = tail(&f);
    assert!(!t.iter().any(|c| c.contains("'/bin/b42d'")), "{t:?}");
}

/// Bug #196: the daemon pane held an idle Claude Code session. Nothing is typed into a pane that
/// runs something other than a plain shell, also when a shell is one of its processes.
#[test]
fn sys33_bug196_up_never_types_the_daemon_command_into_a_pane_that_is_not_a_plain_shell() {
    for (name, procs) in [
        ("claude", &[&["claude"][..]][..]),
        (
            "claude-tool",
            &[&["claude"][..], &["/bin/sh", "-c", "sleep 1"]],
        ),
        ("script", &[&["/bin/sh", "deploy.sh"]]),
        ("vim", &[&["vim", "notes"]]),
    ] {
        let (f, root) = restored(&format!("s33-bug196-{name}"));
        let procs: Vec<String> = procs
            .iter()
            .map(|argv| format!(r#"{{"argv":{argv:?}}}"#))
            .collect();
        std::fs::write(
            root.join("proc-w2:p20.json"),
            format!(
                r#"{{"result":{{"process_info":{{"foreground_processes":[{}]}}}}}}"#,
                procs.join(",")
            ),
        )
        .unwrap();
        let mut r = UpReport::default();
        let e = up_in(&f.herdr, "w2", &up_opts(), "'/bin/b42d'", &mut r).unwrap_err();
        assert!(format!("{e:#}").contains("w2:p20"), "{name}: {e:#}");
        assert!(!r.daemon_started);
        let t = tail(&f);
        assert!(
            !t.iter().any(|c| c.starts_with("pane run")),
            "{name}: {t:?}"
        );
    }
}

/// Bug #196: the same for every other pane that `b42` starts again.
#[test]
fn sys33_bug196_no_restored_pane_is_typed_into_while_it_runs_something_else() {
    let (f, root) = restored("s33-bug196-others");
    let rows = [
        ("w2:p1", "vim notes"),
        ("w2:p5", "claude"),
        ("w2:p2", "vim chat"),
        ("w2:p3", "less log"),
        ("w2:p7", "top"),
        ("w2:p6", "claude"),
        ("w2:p19", "vim hint"),
        ("w2:p21", "claude"),
    ];
    for (pane, c) in rows {
        proc(&root, pane, c);
    }
    layout::ensure_in(&f.herdr, "w2", &opts()).unwrap();
    let t = tail(&f);
    let typed: Vec<&String> = t
        .iter()
        .filter(|c| {
            rows.iter()
                .any(|(p, _)| c.starts_with(&format!("pane run {p} ")))
        })
        .collect();
    assert!(typed.is_empty(), "{typed:?}");
}

/// Bug #196: the same for a run pane.
#[test]
fn sys29_bug196_a_run_pane_that_runs_something_else_is_not_typed_into() {
    let root = tmp("s29-bug196-run");
    let f = fake(
        &root,
        WORKSPACES,
        &panes_json(&[("w2:p20", Some("run-5"), "w2:t2")]),
        true,
    );
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    proc(&root, "w2:p20", "claude");
    let done = panes::ensure_run_panes(&f.herdr, &[5], &[], Path::new("/bin/b42")).unwrap();
    assert!(done.is_empty(), "{done:?}");
    let t = tail(&f);
    assert!(!t.iter().any(|c| c.starts_with("pane run")), "{t:?}");
    // At its shell again, it gets the follower.
    proc(&root, "w2:p20", "/bin/sh");
    let done = panes::ensure_run_panes(&f.herdr, &[5], &[], Path::new("/bin/b42")).unwrap();
    assert_eq!(done, [5]);
}

#[test]
fn sys46_up_moves_a_running_daemon_to_the_strip_without_typing_it_again() {
    let root = tmp("s46-up-old-runs-tab");
    let mut rows = board_rows();
    rows.push(("w2:p7", Some("prs"), "w2:t1"));
    // A runs tab built the old way: the daemon pane on top, a run pane below.
    rows.push(("w2:p20", Some("daemon"), "w2:t2"));
    rows.push(("w2:p22", Some("run-3"), "w2:t2"));
    let f = fake(&root, WORKSPACES, &panes_json(&rows), true);
    std::fs::write(root.join("tabs.json"), TABS_ALL).unwrap();
    for (pane, c) in [
        ("w2:p1", "/bin/b42 board"),
        ("w2:p5", "/bin/b42 inbox"),
        ("w2:p2", "claude"),
        ("w2:p3", "/bin/b42 steps"),
        ("w2:p7", "/bin/b42 prs"),
        ("w2:p6", "/bin/b42 plan"),
        ("w2:p20", "/x/b42d"),
    ] {
        proc(&root, pane, c);
    }
    let mut r = UpReport::default();
    up_in(&f.herdr, "w2", &up_opts(), "'/bin/b42d'", &mut r).unwrap();
    let t = tail(&f);
    assert!(
        t.contains(
            &"pane move w2:p20 --tab w2:t2 --target-pane w1:p9 --split down --ratio 0.8 --no-focus"
                .to_owned()
        ),
        "{t:?}"
    );
    assert!(
        !t.iter().any(|c| c.contains("b42d'")),
        "the daemon runs on, it is not started again: {t:?}"
    );
    assert!(!t.contains(&"pane close w2:p20".to_owned()));
    assert!(!r.daemon_started);
}

#[test]
fn sys46_up_restarts_the_daemon_in_a_new_pane_when_the_old_one_cannot_move() {
    let root = tmp("s46-up-nomove");
    let mut rows = board_rows();
    rows.push(("w2:p7", Some("prs"), "w2:t1"));
    rows.push(("w2:p20", Some("daemon"), "w2:t2"));
    let f = fake(&root, WORKSPACES, &panes_json(&rows), true);
    std::fs::write(root.join("tabs.json"), TABS_ALL).unwrap();
    std::fs::write(root.join("move-fails"), "").unwrap();
    for (pane, c) in [
        ("w2:p1", "/bin/b42 board"),
        ("w2:p5", "/bin/b42 inbox"),
        ("w2:p2", "claude"),
        ("w2:p3", "/bin/b42 steps"),
        ("w2:p7", "/bin/b42 prs"),
        ("w2:p6", "/bin/b42 plan"),
        ("w2:p20", "/x/b42d"),
    ] {
        proc(&root, pane, c);
    }
    let mut r = UpReport::default();
    up_in(&f.herdr, "w2", &up_opts(), "'/bin/b42d'", &mut r).unwrap();
    let t = tail(&f);
    assert!(t.contains(&"pane close w2:p20".to_owned()), "{t:?}");
    assert!(
        t.contains(&"pane run w1:p10 '/bin/b42d'".to_owned()),
        "{t:?}"
    );
    assert!(r.daemon_started);
}

// ---- run panes side by side (SYS-46)

/// `pane layout` JSON for rows of (id, width, height).
fn layout_json(rows: &[(&str, u32, u32)]) -> String {
    let p: Vec<String> = rows
        .iter()
        .map(|(id, w, h)| {
            format!(r#"{{"pane_id":"{id}","rect":{{"x":0,"y":0,"width":{w},"height":{h}}}}}"#)
        })
        .collect();
    format!(r#"{{"result":{{"layout":{{"panes":[{}]}}}}}}"#, p.join(","))
}

/// The `pane split` commands that opening run `99` makes on a runs tab that has the strip and
/// run panes `existing` (ids `w2:p30`, `w2:p31`, ...), whose sizes `layout` gives.
fn open_run(name: &str, existing: usize, layout: &[(&str, u32, u32)]) -> Vec<String> {
    let root = tmp(name);
    let mut rows = vec![
        ("w2:p19", Some("runs"), "w2:t2"),
        ("w2:p20", Some("daemon"), "w2:t2"),
    ];
    let ids: Vec<String> = (0..existing).map(|i| format!("w2:p{}", 30 + i)).collect();
    let labels: Vec<String> = (0..existing).map(|i| format!("run-{}", 10 + i)).collect();
    for (id, l) in ids.iter().zip(&labels) {
        rows.push((id, Some(l), "w2:t2"));
    }
    let f = fake(&root, WORKSPACES, &panes_json(&rows), true);
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    std::fs::write(root.join("layout.json"), layout_json(layout)).unwrap();
    for (i, id) in ids.iter().enumerate() {
        proc(&root, id, &format!("/bin/b42 step follow {}", 10 + i));
    }
    let mut running: Vec<i64> = (0..existing as i64).map(|i| 10 + i).collect();
    running.push(99);
    panes::ensure_run_panes(&f.herdr, &running, &[], Path::new("/bin/b42")).unwrap();
    tail(&f)
        .into_iter()
        .filter(|c| c.starts_with("pane split"))
        .collect()
}

#[test]
fn sys46_the_first_run_takes_the_area_under_the_runs_pane() {
    assert_eq!(
        open_run("s46-run1", 0, &[]),
        ["pane split w2:p19 --direction down --ratio 0.1 --no-focus"]
    );
}

#[test]
fn sys46_the_second_run_splits_the_first_to_the_right_leaving_it_two_thirds() {
    assert_eq!(
        open_run("s46-run2", 1, &[("w2:p30", 180, 38)]),
        ["pane split w2:p30 --direction right --ratio 0.67 --no-focus"]
    );
}

#[test]
fn sys46_the_third_run_splits_the_widest_run_pane_to_the_right() {
    // 67 | 33 columns: the first is the widest, halved it makes three even columns.
    assert_eq!(
        open_run("s46-run3", 2, &[("w2:p30", 120, 38), ("w2:p31", 60, 38)]),
        ["pane split w2:p30 --direction right --no-focus"]
    );
    // Whichever is widest, not the first by position.
    assert_eq!(
        open_run("s46-run3b", 2, &[("w2:p30", 60, 38), ("w2:p31", 120, 38)]),
        ["pane split w2:p31 --direction right --no-focus"]
    );
}

#[test]
fn sys46_from_the_fourth_run_the_largest_run_pane_splits_downwards() {
    // Three columns, the first tallest in area: a grid fills row by row.
    assert_eq!(
        open_run(
            "s46-run4",
            3,
            &[("w2:p30", 60, 38), ("w2:p31", 60, 38), ("w2:p32", 60, 38)]
        ),
        ["pane split w2:p30 --direction down --no-focus"]
    );
    // Five panes: the one with the most room, wherever it is.
    assert_eq!(
        open_run(
            "s46-run6",
            5,
            &[
                ("w2:p30", 60, 19),
                ("w2:p31", 60, 19),
                ("w2:p32", 60, 38),
                ("w2:p33", 60, 19),
                ("w2:p34", 60, 19)
            ]
        ),
        ["pane split w2:p32 --direction down --no-focus"]
    );
}

/// Bug #242: herdr lists a pane whose saved directory is gone with a `restore_error` and never
/// gives it a terminal. `up` says that at once, without asking again.
#[test]
fn bug242_up_fails_at_once_naming_the_restore_error_of_the_daemon_pane() {
    let (mut f, root) = restored("bug242-restore-error");
    let listed = std::fs::read_to_string(root.join("panes.json")).unwrap();
    let why = "Saved directory is unavailable. Restore the directory and restart this session.";
    let with_error = listed.replace(
        r#""pane_id":"w2:p20","#,
        &format!(r#""pane_id":"w2:p20","restore_error":"{why}","#),
    );
    assert_ne!(with_error, listed);
    std::fs::write(root.join("panes.json"), with_error).unwrap();
    let broken = root.join("herdr-broken");
    std::fs::write(
        &broken,
        format!(
            r#"#!/bin/sh
if [ "$1 $2 $4" = "pane process-info w2:p20" ]; then
  echo x >> "{root}/asked"; echo "pane_not_found: pane $4 not found" >&2; exit 1
fi
exec "{root}/herdr" "$@"
"#,
            root = root.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&broken, std::fs::Permissions::from_mode(0o755)).unwrap();
    f.herdr = f.herdr.with_bin(broken);
    let mut r = UpReport::default();
    let e = up_in(&f.herdr, "w2", &up_opts(), "'/bin/b42d'", &mut r).unwrap_err();
    let e = format!("{e:#}");
    for part in ["w2:p20", why, "will not start that pane", "not started"] {
        assert!(e.contains(part), "{part}: {e}");
    }
    assert!(!e.contains("#196"), "{e}");
    let asked = std::fs::read_to_string(root.join("asked")).unwrap();
    assert_eq!(asked.lines().count(), 1, "{asked}");
    assert!(!r.daemon_started);
    let t = tail(&f);
    assert!(!t.iter().any(|c| c.starts_with("pane run")), "{t:?}");
}
