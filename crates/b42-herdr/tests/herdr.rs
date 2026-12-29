mod common;

use b42_herdr::panes::{self, Pane};
use b42_herdr::{HERDR_VARS, Herdr, instance};
use common::*;
use std::path::Path;

fn envs(c: &std::process::Command) -> Vec<(String, Option<String>)> {
    c.get_envs()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.map(|v| v.to_string_lossy().into_owned()),
            )
        })
        .collect()
}

#[test]
fn every_command_sets_xdg_and_removes_all_herdr_variables() {
    let h = Herdr::at(Path::new("/srv/b42")).unwrap();
    let c = h.command(["pane", "list"]);
    let e = envs(&c);
    assert!(e.contains(&("XDG_CONFIG_HOME".into(), Some("/srv/b42/herdr".into()))));
    for v in HERDR_VARS {
        assert!(e.contains(&(v.into(), None)), "{v} is not removed");
    }
    assert_eq!(c.get_program(), "herdr");
}

#[test]
fn no_command_mentions_the_owners_herdr_directory() {
    let home = std::env::var("HOME").unwrap();
    let owners = format!("{home}/.config/herdr");
    let h = Herdr::at(&b42_herdr::home_dir()).unwrap();
    for args in [vec!["server"], vec!["workspace", "list"], vec![]] {
        let c = h.command(&args);
        for a in c.get_args() {
            assert!(!a.to_string_lossy().starts_with(&owners));
        }
        for (_, v) in envs(&c) {
            assert!(!v.unwrap_or_default().starts_with(&owners));
        }
    }
    assert!(!h.socket().starts_with(&owners));
    assert!(!h.config_file().starts_with(&owners));
}

#[test]
fn a_home_that_would_reach_the_owners_herdr_is_refused() {
    let home = std::env::var("HOME").unwrap();
    assert!(Herdr::at(Path::new(&format!("{home}/.config"))).is_err());
    assert!(Herdr::at(Path::new(&format!("{home}/.config/herdr"))).is_err());
    assert!(Herdr::at(Path::new(&format!("{home}/.local/share/bureau42"))).is_ok());
}

#[test]
fn the_config_is_written_once_and_never_overwritten() {
    let root = tmp("config");
    let h = Herdr::at(&root).unwrap();
    assert!(instance::write_config_if_missing(&h).unwrap());
    let text = std::fs::read_to_string(h.config_file()).unwrap();
    assert!(text.contains("[ui.toast]\ndelivery = \"herdr\""));
    assert!(text.contains("[keys]\nprefix = \"ctrl+space\"\n"), "{text}");
    assert!(!text.contains("ctrl+b"), "{text}");
    assert!(text.contains("key = \"prefix+i\""));
    assert!(text.contains("type = \"plugin_action\""));
    assert!(text.contains("command = \"bureau42.open-inbox\""));
    std::fs::write(h.config_file(), "# mine\n").unwrap();
    assert!(!instance::write_config_if_missing(&h).unwrap());
    assert_eq!(
        std::fs::read_to_string(h.config_file()).unwrap(),
        "# mine\n"
    );
}

#[test]
fn the_plugin_is_written_under_the_instance() {
    let root = tmp("plugin");
    let h = Herdr::at(&root).unwrap();
    let dir = instance::write_plugin(&h).unwrap();
    assert_eq!(dir, root.join("herdr/plugin"));
    let m = std::fs::read_to_string(dir.join("herdr-plugin.toml")).unwrap();
    assert!(m.contains("id = \"bureau42\""));
    assert!(dir.join("open-inbox.sh").exists());
}

#[test]
fn run_panes_are_found_by_label() {
    let panes = panes::parse_panes(PANES).unwrap();
    assert_eq!(panes.len(), 3);
    assert_eq!(
        panes[1],
        Pane {
            id: "w2:p2".into(),
            label: Some("run-7".into()),
            tab_id: Some("w2:t1".into()),
            restore_error: None,
        }
    );
    assert_eq!(panes::missing_runs(&[7, 8, 9], &panes), vec![8, 9]);
    assert_eq!(
        panes::parse_workspace_id(WORKSPACES, "bureau").unwrap(),
        Some("w2".into())
    );
    assert_eq!(panes::parse_workspace_id(WORKSPACES, "nope").unwrap(), None);
}

fn tails(f: &Fake) -> Vec<String> {
    f.calls()
        .iter()
        .map(|c| c.split(" :: ").nth(1).unwrap().to_owned())
        .collect()
}

#[test]
fn sys29_the_runs_tab_is_created_once_and_its_own_pane_follows_the_first_run() {
    let root = tmp("open");
    let f = fake(&root, WORKSPACES, PANES, true);
    std::fs::write(root.join("after-create-panes.json"), PANES_NEW_TAB).unwrap();
    std::fs::write(root.join("after-create-tabs.json"), TABS_WITH_RUNS).unwrap();
    let opened = panes::ensure_run_panes(&f.herdr, &[7, 8], &[], Path::new("/bin/b42")).unwrap();
    assert_eq!(opened, vec![8]);
    let calls = f.calls();
    let xdg = f.herdr.dir().display().to_string();
    assert!(calls.iter().all(|c| c.starts_with(&format!("XDG={xdg} "))));
    assert_eq!(
        tails(&f),
        vec![
            "workspace list",
            "workspace list",
            "pane list --workspace w2",
            "pane process-info --pane w2:p2",
            "tab list",
            "tab create --workspace w2 --label runs --no-focus",
            "pane list --workspace w2",
            "pane rename w2:p20 run-8",
            "pane run w2:p20 '/bin/b42' step follow 8",
        ]
    );
}

#[test]
fn sys29_a_second_run_splits_right_off_the_first_run_pane_on_the_runs_tab() {
    let root = tmp("second");
    let panes_json = r#"{"result":{"panes":[{"pane_id":"w2:p1","label":"b42d","tab_id":"w2:t1"},{"pane_id":"w2:p20","label":"run-8","tab_id":"w2:t2"}]}}"#;
    let f = fake(&root, WORKSPACES, panes_json, true);
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    std::fs::write(
        root.join("proc-w2:p20.json"),
        r#"{"result":{"process_info":{"foreground_processes":[{"argv":["/bin/b42","step","follow","8"]}]}}}"#,
    )
    .unwrap();
    let opened = panes::ensure_run_panes(&f.herdr, &[8, 9], &[], Path::new("b42")).unwrap();
    assert_eq!(opened, vec![9]);
    let t = tails(&f);
    assert!(!t.iter().any(|c| c.starts_with("tab create")));
    assert!(t.contains(&"pane split w2:p20 --direction right --ratio 0.67 --no-focus".to_owned()));
    assert!(t.contains(&"pane rename w1:p9 run-9".to_owned()));
    assert!(!t.iter().any(|c| c.starts_with("pane close")));
}

#[test]
fn sys29_run_panes_of_ended_and_unknown_runs_are_closed_wherever_they_are() {
    let root = tmp("close");
    let panes_json = r#"{"result":{"panes":[{"pane_id":"w2:p1","label":"b42d","tab_id":"w2:t1"},{"pane_id":"w2:p2","label":"run-3","tab_id":"w2:t1"},{"pane_id":"w2:p20","label":"run-4","tab_id":"w2:t2"},{"pane_id":"w2:p21","label":"run-5","tab_id":"w2:t2"},{"pane_id":"w2:p22","label":"run-6","tab_id":"w2:t2"},{"pane_id":"w2:p23","label":"notes","tab_id":"w2:t2"}]}}"#;
    let f = fake(&root, WORKSPACES, panes_json, true);
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    // 3: old pane on tab 1 (unknown or over); 4: over; 5: ended 9 min ago; 6: running.
    let opened = panes::ensure_run_panes(&f.herdr, &[6], &[5], Path::new("b42")).unwrap();
    assert!(opened.is_empty());
    let closed: Vec<String> = tails(&f)
        .into_iter()
        .filter(|c| c.starts_with("pane close"))
        .collect();
    assert_eq!(closed, vec!["pane close w2:p2", "pane close w2:p20"]);
}

#[test]
fn all_panes_present_opens_nothing() {
    let root = tmp("present");
    let f = fake(&root, WORKSPACES, PANES, true);
    assert!(
        panes::ensure_run_panes(&f.herdr, &[7], &[], Path::new("b42"))
            .unwrap()
            .is_empty()
    );
    assert!(!f.calls().iter().any(|c| c.contains("pane split")));
}

#[test]
fn without_a_running_herdr_the_panes_are_skipped_silently() {
    let root = tmp("down");
    let f = fake(&root, WORKSPACES, PANES, false);
    assert!(
        panes::ensure_run_panes(&f.herdr, &[7, 8], &[], Path::new("b42"))
            .unwrap()
            .is_empty()
    );
    assert!(f.calls().is_empty(), "no herdr call without a socket");
}

#[test]
fn without_a_bureau_workspace_nothing_is_opened() {
    let root = tmp("nows");
    let ws = r#"{"result":{"workspaces":[{"label":"other","workspace_id":"w1"}]}}"#;
    let f = fake(&root, ws, PANES, true);
    assert!(
        panes::ensure_run_panes(&f.herdr, &[8], &[], Path::new("b42"))
            .unwrap()
            .is_empty()
    );
    assert!(!f.calls().iter().any(|c| c.contains("pane split")));
}

#[test]
fn the_follow_command_quotes_the_path() {
    assert_eq!(
        panes::follow_command(Path::new("/a b/it's/b42"), 3),
        "'/a b/it'\\''s/b42' step follow 3"
    );
}

#[test]
fn the_panes_find_the_owners_gh_login() {
    let gh = |a: Option<&str>, b: Option<&str>, c: Option<&str>| {
        instance::gh_config_dir(a.map(Into::into), b.map(Into::into), c.map(Into::into))
    };
    assert_eq!(gh(Some("/g"), Some("/x"), Some("/h")), Some("/g".into()));
    assert_eq!(gh(None, Some("/x"), Some("/h")), Some("/x/gh".into()));
    assert_eq!(
        gh(Some(""), Some(""), Some("/h")),
        Some("/h/.config/gh".into())
    );
    assert_eq!(gh(None, None, None), None);
}

#[test]
fn the_instance_panes_use_a_plain_sh() {
    assert!(
        instance::CONFIG
            .contains("[terminal]\ndefault_shell = \"/bin/sh\"\nshell_mode = \"non_login\"")
    );
}

#[test]
fn a_restored_pane_is_told_apart_from_a_running_program() {
    let info = |argv: &str| {
        format!(r#"{{"result":{{"process_info":{{"foreground_processes":[{{"argv":{argv}}}]}}}}}}"#)
    };
    let sh = panes::parse_foreground(&info(r#"["/bin/sh"]"#)).unwrap();
    // SYS-65: the supervisor counts as the daemon, also while it has no `b42d` child.
    let s = panes::parse_foreground(&info(r#"["/x/current/b42","supervise"]"#)).unwrap();
    assert!(panes::is_daemon(&s[0]));
    let d = panes::parse_foreground(&info(r#"["/x/release/b42d"]"#)).unwrap();
    let f = panes::parse_foreground(&info(r#"["/x/b42","step","follow","7"]"#)).unwrap();
    assert!(!panes::is_daemon(&sh[0]) && panes::is_daemon(&d[0]));
    assert!(panes::is_follow(&f[0], 7) && !panes::is_follow(&f[0], 8));
    assert!(!panes::is_follow(&sh[0], 7) && !panes::is_follow(&d[0], 7));
}

fn parsed(text: &str) -> toml::Table {
    text.parse().unwrap()
}

fn assert_look(t: &toml::Table) {
    let ui = t["ui"].as_table().unwrap();
    assert_eq!(ui["sidebar_start_collapsed"].as_bool(), Some(true));
    assert_eq!(ui["sidebar_collapsed_mode"].as_str(), Some("compact"));
    assert_eq!(ui["agent_panel_sort"].as_str(), Some("priority"));
    let right = ui["tab_bar_right"].as_array().unwrap();
    assert_eq!(right.len(), 1);
    assert_eq!(right[0]["type"].as_str(), Some("command"));
    assert_eq!(right[0]["command"].as_str(), Some("b42 status --line"));
    let rows = |k: &str| -> Vec<Vec<String>> {
        ui["sidebar"][k]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                r.as_array()
                    .unwrap()
                    .iter()
                    .map(|c| c.as_str().unwrap().to_string())
                    .collect()
            })
            .collect()
    };
    assert_eq!(
        rows("spaces"),
        vec![
            vec!["state_icon", "workspace", "$b42_needs"],
            vec!["$b42_state"]
        ]
    );
    assert_eq!(
        rows("agents"),
        vec![vec!["state_icon", "agent"], vec!["$b42_run"]]
    );
}

#[test]
fn u2_a_new_config_has_the_look_and_keeps_the_old_settings() {
    let h = Herdr::at(&tmp("u2-new")).unwrap();
    assert!(instance::write_config_if_missing(&h).unwrap());
    let t = parsed(&std::fs::read_to_string(h.config_file()).unwrap());
    assert_look(&t);
    assert_eq!(t["ui"]["toast"]["delivery"].as_str(), Some("herdr"));
    assert_eq!(t["terminal"]["default_shell"].as_str(), Some("/bin/sh"));
    assert_eq!(t["keys"]["prefix"].as_str(), Some("ctrl+space"));
    let keys = t["keys"]["command"].as_array().unwrap();
    assert_eq!(keys.len(), 1, "one mechanism for prefix+i");
    assert_eq!(keys[0]["key"].as_str(), Some("prefix+i"));
    assert_eq!(keys[0]["command"].as_str(), Some("bureau42.open-inbox"));
    // Already there: nothing to add.
    assert!(!instance::add_ui_if_missing(&h).unwrap());
}

#[test]
fn u2_an_old_config_gets_the_look_once_and_keeps_its_lines() {
    let h = Herdr::at(&tmp("u2-old")).unwrap();
    std::fs::create_dir_all(h.config_file().parent().unwrap()).unwrap();
    let old = "# mine\n[ui.toast]\ndelivery = \"herdr\"\n\n[[keys.command]]\nkey = \"prefix+i\"\ntype = \"plugin_action\"\ncommand = \"bureau42.open-inbox\"";
    std::fs::write(h.config_file(), old).unwrap();
    assert!(instance::add_ui_if_missing(&h).unwrap());
    let text = std::fs::read_to_string(h.config_file()).unwrap();
    assert!(text.starts_with(old));
    assert_look(&parsed(&text));
    assert!(!instance::add_ui_if_missing(&h).unwrap());
    assert_eq!(std::fs::read_to_string(h.config_file()).unwrap(), text);
}

#[test]
fn u2_a_config_that_defines_ui_itself_is_left_alone() {
    let h = Herdr::at(&tmp("u2-own")).unwrap();
    std::fs::create_dir_all(h.config_file().parent().unwrap()).unwrap();
    std::fs::write(h.config_file(), "[ui]\nagent_panel_sort = \"name\"\n").unwrap();
    assert!(!instance::add_ui_if_missing(&h).unwrap());
    assert_eq!(
        std::fs::read_to_string(h.config_file()).unwrap(),
        "[ui]\nagent_panel_sort = \"name\"\n"
    );
}

fn prefix_migration(name: &str, old: &str) -> (bool, String, Herdr) {
    let h = Herdr::at(&tmp(name)).unwrap();
    std::fs::create_dir_all(h.config_file().parent().unwrap()).unwrap();
    std::fs::write(h.config_file(), old).unwrap();
    let changed = instance::migrate_prefix(&h).unwrap();
    let text = std::fs::read_to_string(h.config_file()).unwrap();
    parsed(&text);
    (changed, text, h)
}

#[test]
fn a_config_without_a_prefix_gets_ctrl_space_before_the_commands() {
    let old = "# mine\n[ui.toast]\ndelivery = \"herdr\"\n\n[[keys.command]]\nkey = \"prefix+i\"\ntype = \"plugin_action\"\ncommand = \"bureau42.open-inbox\"\n";
    let (changed, text, h) = prefix_migration("prefix-none", old);
    assert!(changed);
    let t = parsed(&text);
    assert_eq!(t["keys"]["prefix"].as_str(), Some("ctrl+space"));
    assert_eq!(t["keys"]["command"].as_array().unwrap().len(), 1);
    assert!(text.find("[keys]").unwrap() < text.find("[[keys.command]]").unwrap());
    assert!(text.contains("# mine"));
    // Idempotent.
    assert!(!instance::migrate_prefix(&h).unwrap());
    assert_eq!(std::fs::read_to_string(h.config_file()).unwrap(), text);
}

#[test]
fn a_config_without_any_keys_table_gets_one() {
    let (changed, text, _) = prefix_migration("prefix-nokeys", "[ui.toast]\ndelivery = \"herdr\"");
    assert!(changed);
    assert_eq!(parsed(&text)["keys"]["prefix"].as_str(), Some("ctrl+space"));
}

#[test]
fn an_existing_keys_table_gets_the_prefix_added() {
    let (changed, text, _) = prefix_migration("prefix-keys", "[keys]\nhelp = \"prefix+?\"\n");
    assert!(changed);
    let t = parsed(&text);
    assert_eq!(t["keys"]["prefix"].as_str(), Some("ctrl+space"));
    assert_eq!(t["keys"]["help"].as_str(), Some("prefix+?"));
}

#[test]
fn the_old_ctrl_b_prefix_is_replaced() {
    let (changed, text, h) = prefix_migration(
        "prefix-b",
        "[keys]\nprefix = \"ctrl+b\"\nhelp = \"prefix+?\"\n",
    );
    assert!(changed);
    let t = parsed(&text);
    assert_eq!(t["keys"]["prefix"].as_str(), Some("ctrl+space"));
    assert_eq!(t["keys"]["help"].as_str(), Some("prefix+?"));
    assert!(!instance::migrate_prefix(&h).unwrap());
}

#[test]
fn a_prefix_the_owner_chose_is_kept() {
    for old in [
        "[keys]\nprefix = \"f12\"\n",
        "[keys]\nprefix = [\"ctrl+b\", \"f12\"]\n",
    ] {
        let (changed, text, _) = prefix_migration("prefix-own", old);
        assert!(!changed);
        assert_eq!(text, old);
    }
}

#[test]
fn ctrl_space_already_there_is_unchanged() {
    let old = "[keys]\nprefix = \"ctrl+space\"\n";
    let (changed, text, _) = prefix_migration("prefix-same", old);
    assert!(!changed);
    assert_eq!(text, old);
}

/// Run the plugin's `open-inbox.sh` against a fake herdr that prints `panes`
/// for `pane list`; the panes in `live` run the Inbox (their `process-info`
/// shows `b42 inbox`). Returns the calls it made.
fn open_inbox_calls(name: &str, panes: &str, live: &[&str]) -> Vec<String> {
    let root = common::tmp(name);
    let f = common::fake(&root, "{}", panes, true);
    for id in live {
        std::fs::write(
            root.join(format!("proc-{id}.json")),
            r#"{"result":{"process_info":{"foreground_processes":[{"argv":["b42","inbox"],"cmdline":"b42 inbox","name":"b42"}]}}}"#,
        )
        .unwrap();
    }
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../herdr/plugin/open-inbox.sh"
    );
    let bin = root.join("herdr");
    let st = std::process::Command::new("sh")
        .arg(script)
        .env("HERDR_BIN_PATH", &bin)
        .status()
        .unwrap();
    assert!(st.success());
    f.calls()
        .iter()
        .map(|c| c.split(" :: ").nth(1).unwrap().to_string())
        .collect()
}

/// herdr 0.9.5's real `pane list` line: "label" before "pane_id", more fields
/// around them.
const PANES_WITH_INBOX: &str = r#"{"id":"cli:pane:list","result":{"panes":[{"agent_status":"unknown","cwd":"/x","focused":false,"label":"b42d","pane_id":"w2:p1","revision":0,"scroll":{"max_offset_from_bottom":3,"offset_from_bottom":0,"viewport_rows":2},"tab_id":"w2:t1"},{"agent_status":"unknown","cwd":"/x/plugin","focused":false,"label":"b42 Inbox","pane_id":"w2:p4","revision":0,"scroll":{"max_offset_from_bottom":0,"offset_from_bottom":0,"viewport_rows":57},"tab_id":"w2:t1"}]}}"#;

#[test]
fn prefix_i_opens_the_inbox_when_none_is_open() {
    let calls = open_inbox_calls(
        "inbox-none",
        r#"{"result":{"panes":[{"label":"b42d","pane_id":"w2:p1"}]}}"#,
        &[],
    );
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(calls[0], "pane list");
    assert!(calls[1].starts_with("plugin pane open --plugin bureau42 --entrypoint inbox"));
}

#[test]
fn prefix_i_focuses_the_open_inbox_instead_of_opening_another() {
    let calls = open_inbox_calls("inbox-open", PANES_WITH_INBOX, &["w2:p4"]);
    assert_eq!(
        calls,
        vec![
            "pane list",
            "pane process-info --pane w2:p4",
            "plugin pane focus w2:p4"
        ]
    );
}

#[test]
fn prefix_i_closes_an_inbox_pane_that_a_restart_left_as_a_shell() {
    let calls = open_inbox_calls("inbox-stale", PANES_WITH_INBOX, &[]);
    assert_eq!(calls.len(), 4, "{calls:?}");
    assert_eq!(calls[1], "pane process-info --pane w2:p4");
    assert_eq!(calls[2], "pane close w2:p4");
    assert!(calls[3].starts_with("plugin pane open --plugin bureau42 --entrypoint inbox"));
}

#[test]
fn prefix_i_finds_the_inbox_whatever_the_field_order() {
    let calls = open_inbox_calls(
        "inbox-order",
        r#"{"result":{"panes":[{"pane_id":"w2:p4","label":"b42 Inbox"}]}}"#,
        &["w2:p4"],
    );
    assert_eq!(calls.last().unwrap(), "plugin pane focus w2:p4");
}

#[test]
fn the_inbox_entrypoint_runs_the_pane_program_directly() {
    // herdr spawns this argv without a shell (checked on a running herdr
    // 0.9.5: `exec` failed with "Unable to spawn exec"), and the pane closes
    // when the program exits.
    let manifest = include_str!("../../../herdr/plugin/herdr-plugin.toml");
    let t: toml::Table = manifest.parse().unwrap();
    let cmd: Vec<&str> = t["panes"][0]["command"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(cmd, ["b42", "inbox"]);
}

mod u7 {
    use super::common::*;
    use b42_herdr::layout::{self, Kind, Opts};
    use std::path::PathBuf;

    fn opts() -> Opts {
        Opts {
            b42: PathBuf::from("/bin/b42"),
            repo: PathBuf::from("/src/bureau42"),
        }
    }

    fn tail(f: &Fake) -> Vec<String> {
        f.calls()
            .iter()
            .map(|c| c.split(" :: ").nth(1).unwrap().to_owned())
            .collect()
    }

    /// A claude on PATH for the test, so the chat has a command.
    fn with_claude() -> PathBuf {
        let d = tmp("claude-bin");
        let c = d.join("claude");
        std::fs::write(&c, "").unwrap();
        let old = std::env::var_os("PATH").unwrap_or_default();
        let mut p = std::ffi::OsString::from(d.as_os_str());
        p.push(":");
        p.push(old);
        // SAFETY: the tests of this module run in one thread (see `serial`).
        unsafe { std::env::set_var("PATH", p) };
        d
    }

    fn panes_json(rows: &[(&str, &str)]) -> String {
        let p: Vec<String> = rows
            .iter()
            .map(|(l, id)| {
                format!(r#"{{"label":"{l}","pane_id":"{id}","focused":false,"tab_id":"w2:t1"}}"#)
            })
            .collect();
        format!(r#"{{"result":{{"panes":[{}]}}}}"#, p.join(","))
    }

    fn proc(f: &Fake, root: &std::path::Path, pane: &str, cmdline: &str) {
        let _ = f;
        std::fs::write(
            root.join(format!("proc-{pane}.json")),
            format!(
                r#"{{"result":{{"process_info":{{"foreground_processes":[{{"cmdline":"{cmdline}"}}]}}}}}}"#
            ),
        )
        .unwrap();
    }

    const ALL: [(&str, &str); 10] = [
        ("board", "w2:p1"),
        ("inbox", "w2:p5"),
        ("chat", "w2:p2"),
        ("steps", "w2:p3"),
        ("prs", "w2:p4"),
        ("roadmap", "w2:p6"),
        ("plan-selected", "w2:p10"),
        ("plan-chat", "w2:p7"),
        ("cost", "w2:p8"),
        ("db", "w2:p9"),
    ];

    /// What `pane list` shows once the `plan` tab exists: its own pane.
    const PANES_WITH_NEW_PLAN_PANE: &str = r#"{"result":{"panes":[{"label":"b42d","pane_id":"w2:p1","tab_id":"w2:t1"},{"pane_id":"w2:p20","tab_id":"w2:t2"}]}}"#;
    const PLAN_TAB_CREATED: &str = r#"{"result":{"tabs":[{"label":"1","number":1,"tab_id":"w2:t1","workspace_id":"w2"},{"label":"plan","number":3,"tab_id":"w2:t2","workspace_id":"w2"}]}}"#;

    /// The words a POSIX shell makes of `cmd`, as when it is typed into a pane.
    fn shell_words(cmd: &str) -> Vec<String> {
        let out = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(format!("printf '%s\\0' {cmd}"))
            .current_dir(tmp("shell-words"))
            .output()
            .unwrap();
        assert!(out.status.success(), "the shell refuses: {cmd}");
        let out = String::from_utf8(out.stdout).unwrap();
        out.strip_suffix('\0')
            .unwrap()
            .split('\0')
            .map(str::to_owned)
            .collect()
    }

    /// The system prompt in `plan_chat_command()`: the command is `claude
    /// --append-system-prompt <text>`, with the text as one shell word.
    fn prompt() -> String {
        let cmd = layout::plan_chat_command();
        // One line: it is typed into a pane (and the fake herdr logs lines).
        assert!(!cmd.contains('\n'), "{cmd}");
        let mut words = shell_words(&cmd);
        assert_eq!(words.len(), 3, "{words:?}");
        assert_eq!(words[..2], ["claude", "--append-system-prompt"]);
        words.pop().unwrap()
    }

    fn assert_names_the_commands_and_the_rule(text: &str) {
        for c in [
            "b42 feature list",
            "b42 feature earlier",
            "b42 feature later",
            "b42 feature park",
            "b42 feature release",
            "b42 feature \"<text>\" --milestone",
            "b42 milestone new",
            "b42 milestone add",
            "b42 milestone move",
            "b42 milestone remove",
        ] {
            assert!(text.contains(c), "`{c}` is not named: {text}");
        }
        assert!(
            text.to_lowercase()
                .contains("only after the owner says yes"),
            "the rule to wait for a yes is missing: {text}"
        );
    }

    #[test]
    fn f149_the_chat_plans_the_plan_chat_command_names_the_planning_commands() {
        assert_names_the_commands_and_the_rule(&prompt());
    }

    #[test]
    fn f149_plan_chat_a_running_claude_with_the_prompt_is_still_recognised() {
        let words = shell_words(&layout::plan_chat_command());
        assert!(Kind::PlanChat.is_running(&words), "{words:?}");
        let mut node = vec!["node".to_owned(), "/u/bin/claude".to_owned()];
        node.extend_from_slice(&words[1..]);
        assert!(Kind::PlanChat.is_running(&node), "{node:?}");
    }

    // One test: it changes PATH, which the others of this module read.
    #[test]
    fn layout_fresh_idempotent_and_restart() {
        let plan_chat = layout::plan_chat_command();
        assert_names_the_commands_and_the_rule(&prompt());

        // without `claude` on PATH both chats stay a shell
        let path = std::env::var_os("PATH").unwrap_or_default();
        let without = std::env::join_paths(
            std::env::split_paths(&path).filter(|d| !d.join("claude").is_file()),
        )
        .unwrap();
        // SAFETY: the tests of this module run in one thread (see `serial`).
        unsafe { std::env::set_var("PATH", without) };
        let none = (Kind::PlanChat.command(&opts()), Kind::Chat.command(&opts()));
        // SAFETY: as above.
        unsafe { std::env::set_var("PATH", path) };
        assert_eq!(none, (None, None));

        with_claude();
        assert_eq!(
            Kind::PlanChat.command(&opts()).as_deref(),
            Some(plan_chat.as_str())
        );
        assert_eq!(Kind::Chat.command(&opts()).as_deref(), Some("claude"));
        let run_plan_chat = format!("pane run w1:p16 {plan_chat}");

        // fresh
        let root = tmp("u7-fresh");
        let f = fake(&root, WORKSPACES, &panes_json(&[("b42d", "w2:p1")]), true);
        std::fs::write(
            root.join("after-create-panes.json"),
            PANES_WITH_NEW_PLAN_PANE,
        )
        .unwrap();
        let daemon = layout::build(&f.herdr, "w2", "w2:p1", &opts()).unwrap();
        assert_eq!(daemon.as_deref(), Some("w1:p13"));
        let shell = b42_herdr::panes::user_shell();
        let run_hint = format!("pane run w2:p20 {}", b42_herdr::panes::hint_command());
        let run_cli = format!(
            "pane run w1:p14 cd '/src/bureau42' && exec '{}' -l",
            shell.display()
        );
        assert_eq!(
            tail(&f),
            vec![
                "pane split w2:p1 --direction right --ratio 0.32 --cwd /src/bureau42 --no-focus",
                "pane split w1:p9 --direction right --ratio 0.71 --no-focus",
                "pane split w1:p10 --direction down --ratio 0.6 --no-focus",
                "pane split w2:p1 --direction down --ratio 0.5 --no-focus",
                "pane rename w2:p1 board",
                "pane run w2:p1 '/bin/b42' board",
                "pane rename w1:p12 inbox",
                "pane run w1:p12 '/bin/b42' inbox",
                "pane rename w1:p9 chat",
                "pane run w1:p9 claude",
                "pane rename w1:p10 steps",
                "pane run w1:p10 '/bin/b42' steps",
                "pane rename w1:p11 prs",
                "pane run w1:p11 '/bin/b42' prs",
                "tab list",
                "tab rename w2:t1 board",
                "pane list --workspace w2",
                // The strip is made on the runs tab, before the plan tab: the tab's own pane is
                // the `runs` pane, the daemon pane is split off below it, `cli` beside that.
                "tab list",
                "tab create --workspace w2 --label runs --no-focus",
                "pane list --workspace w2",
                "pane rename w2:p20 runs",
                run_hint.as_str(),
                "pane split w2:p20 --direction down --ratio 0.8 --no-focus",
                "pane rename w1:p13 daemon",
                "pane split w1:p13 --direction right --ratio 0.5 --cwd /src/bureau42 --no-focus",
                "pane rename w1:p14 cli",
                run_cli.as_str(),
                "pane list --workspace w2",
                "tab list",
                "tab create --workspace w2 --label plan --no-focus",
                "pane list --workspace w2",
                "pane split w2:p20 --direction down --ratio 0.72 --no-focus",
                "pane split w1:p15 --direction right --ratio 0.6 --cwd /src/bureau42 --no-focus",
                "pane rename w2:p20 roadmap",
                "pane run w2:p20 '/bin/b42' plan",
                "pane rename w1:p15 plan-selected",
                "pane run w1:p15 '/bin/b42' plan-selected",
                "pane rename w1:p16 plan-chat",
                run_plan_chat.as_str(),
                // The data tab (SYS-45) comes after the plan tab.
                "pane list --workspace w2",
                "tab list",
                "tab create --workspace w2 --label data --no-focus",
                "pane list --workspace w2",
                "pane split w2:p20 --direction right --ratio 0.65 --no-focus",
                "pane rename w2:p20 cost",
                "pane run w2:p20 '/bin/b42' cost",
                "pane rename w1:p17 db",
                "pane run w1:p17 '/bin/b42' db",
                // Then the tabs are put in order (the order is read from the tab list).
                "tab list",
            ]
        );

        // idempotent: every pane runs its program, the tab is named
        let root = tmp("u7-idem");
        let f = fake(&root, WORKSPACES, &panes_json(&ALL), true);
        std::fs::write(
            root.join("tabs.json"),
            r#"{"result":{"tabs":[{"label":"board","number":1,"tab_id":"w2:t1","workspace_id":"w2"}]}}"#,
        )
        .unwrap();
        proc(&f, &root, "w2:p1", "/bin/b42 board");
        proc(&f, &root, "w2:p5", "b42 inbox");
        proc(&f, &root, "w2:p2", "claude");
        proc(&f, &root, "w2:p3", "/bin/b42 steps");
        proc(&f, &root, "w2:p4", "/bin/b42 prs");
        proc(&f, &root, "w2:p6", "/bin/b42 plan");
        proc(&f, &root, "w2:p10", "/bin/b42 plan-selected");
        // the plan chat as it runs: `claude` with the prompt as one argument
        std::fs::write(
            root.join("proc-w2:p7.json"),
            serde_json::json!({"result": {"process_info": {"foreground_processes": [
                {"argv": shell_words(&plan_chat)}
            ]}}})
            .to_string(),
        )
        .unwrap();
        proc(&f, &root, "w2:p8", "/bin/b42 cost");
        proc(&f, &root, "w2:p9", "/bin/b42 db");
        let again = layout::up_existing(&f.herdr, "w2", &opts()).unwrap();
        assert!(again.is_empty());
        let t = tail(&f);
        assert!(!t.iter().any(|c| c.starts_with("pane split")), "{t:?}");
        assert!(!t.iter().any(|c| c.starts_with("pane run")), "{t:?}");
        assert!(!t.iter().any(|c| c.starts_with("tab rename")), "{t:?}");

        // restart: a plain shell gets its command again, a running one not
        let root = tmp("u7-restart");
        let f = fake(&root, WORKSPACES, &panes_json(&ALL), true);
        proc(&f, &root, "w2:p1", "/bin/sh");
        proc(&f, &root, "w2:p5", "/bin/b42 inbox");
        proc(&f, &root, "w2:p2", "/bin/sh");
        proc(&f, &root, "w2:p3", "/bin/sh");
        proc(&f, &root, "w2:p4", "/bin/sh");
        proc(&f, &root, "w2:p6", "/bin/sh");
        proc(&f, &root, "w2:p10", "/bin/sh");
        proc(&f, &root, "w2:p7", "/bin/sh");
        proc(&f, &root, "w2:p8", "/bin/sh");
        proc(&f, &root, "w2:p9", "/bin/sh");
        let done = layout::ensure_in(&f.herdr, "w2", &opts()).unwrap();
        assert_eq!(
            done,
            vec![
                "board",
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
        let runs: Vec<String> = tail(&f)
            .into_iter()
            .filter(|c| c.starts_with("pane run"))
            .collect();
        let restart_plan_chat = format!("pane run w2:p7 {plan_chat}");
        assert_eq!(
            runs,
            vec![
                "pane run w2:p1 '/bin/b42' board",
                "pane run w2:p3 '/bin/b42' steps",
                "pane run w2:p2 claude",
                "pane run w2:p4 '/bin/b42' prs",
                "pane run w2:p6 '/bin/b42' plan",
                "pane run w2:p10 '/bin/b42' plan-selected",
                restart_plan_chat.as_str(),
                "pane run w2:p8 '/bin/b42' cost",
                "pane run w2:p9 '/bin/b42' db",
            ]
        );

        // a workspace from before U9: `up` adds the plan tab, once
        let root = tmp("u9-old");
        let old: Vec<_> = ALL[..5].to_vec();
        let f = fake(&root, WORKSPACES, &panes_json(&old), true);
        std::fs::write(
            root.join("after-create-panes.json"),
            PANES_WITH_NEW_PLAN_PANE,
        )
        .unwrap();
        std::fs::write(root.join("after-create-tabs.json"), PLAN_TAB_CREATED).unwrap();
        for (pane, c) in [
            ("w2:p1", "/bin/b42 board"),
            ("w2:p5", "/bin/b42 inbox"),
            ("w2:p2", "claude"),
            ("w2:p3", "/bin/b42 steps"),
        ] {
            proc(&f, &root, pane, c);
        }
        let done = layout::up_existing(&f.herdr, "w2", &opts()).unwrap();
        assert_eq!(
            done,
            vec!["roadmap", "plan-selected", "plan-chat", "cost", "db"]
        );
        let t = tail(&f);
        assert!(
            t.contains(&"tab create --workspace w2 --label plan --no-focus".to_owned()),
            "{t:?}"
        );
        assert!(
            t.contains(&"pane rename w2:p20 roadmap".to_owned())
                && t.contains(&"pane rename w1:p9 plan-selected".to_owned())
                && t.contains(&"pane rename w1:p10 plan-chat".to_owned()),
            "the three panes are labelled: {t:?}"
        );
        assert!(
            t.contains(&format!("pane run w1:p10 {plan_chat}")),
            "the added plan chat gets the command: {t:?}"
        );
        // a workspace from before SYS-45: `up` adds the data tab, once, after the plan tab
        let root = tmp("s45-old");
        let before: Vec<_> = ALL[..8].to_vec();
        let f = fake(&root, WORKSPACES, &panes_json(&before), true);
        std::fs::write(
            root.join("tabs.json"),
            r#"{"result":{"tabs":[{"label":"board","number":1,"tab_id":"w2:t1","workspace_id":"w2"},{"label":"plan","number":3,"tab_id":"w2:t3","workspace_id":"w2"}]}}"#,
        )
        .unwrap();
        std::fs::write(
            root.join("after-create-panes.json"),
            PANES_WITH_NEW_PLAN_PANE,
        )
        .unwrap();
        for (pane, c) in [
            ("w2:p1", "/bin/b42 board"),
            ("w2:p5", "/bin/b42 inbox"),
            ("w2:p2", "claude"),
            ("w2:p3", "/bin/b42 steps"),
            ("w2:p4", "/bin/b42 prs"),
            ("w2:p6", "/bin/b42 plan"),
            ("w2:p10", "/bin/b42 plan-selected"),
            ("w2:p7", "claude"),
        ] {
            proc(&f, &root, pane, c);
        }
        let done = layout::up_existing(&f.herdr, "w2", &opts()).unwrap();
        assert_eq!(done, vec!["cost", "db"]);
        let t = tail(&f);
        assert!(
            t.contains(&"tab create --workspace w2 --label data --no-focus".to_owned()),
            "{t:?}"
        );
        assert!(
            t.contains(&"pane split w2:p20 --direction right --ratio 0.65 --no-focus".to_owned()),
            "the DB pane takes the right 35 %: {t:?}"
        );
        assert!(
            t.contains(&"pane run w2:p20 '/bin/b42' cost".to_owned())
                && t.contains(&"pane run w1:p9 '/bin/b42' db".to_owned()),
            "{t:?}"
        );
        // a data tab or pane the owner closed stays closed
        let root = tmp("s45-closed");
        let f = fake(&root, WORKSPACES, &panes_json(&before), true);
        std::fs::write(
            root.join("tabs.json"),
            r#"{"result":{"tabs":[{"label":"data","number":4,"tab_id":"w2:t4","workspace_id":"w2"}]}}"#,
        )
        .unwrap();
        assert!(!layout::ensure_data_tab(&f.herdr, "w2", &opts()).unwrap());
        assert!(!tail(&f).iter().any(|c| c.starts_with("tab create")));
        let f = fake(&tmp("s45-panes"), WORKSPACES, &panes_json(&ALL), true);
        assert!(!layout::ensure_data_tab(&f.herdr, "w2", &opts()).unwrap());

        // a tab named plan that exists is left alone, even without panes
        let root = tmp("u9-closed");
        let f = fake(&root, WORKSPACES, &panes_json(&old), true);
        std::fs::write(root.join("tabs.json"), PLAN_TAB_CREATED).unwrap();
        assert!(!layout::ensure_plan_tab(&f.herdr, "w2", &opts()).unwrap());
        assert!(!tail(&f).iter().any(|c| c.starts_with("tab create")));
    }

    #[test]
    fn f149_the_plan_tab_is_the_roadmap_over_the_selected_feature_and_the_chat() {
        let l = layout::plan_layout();
        let leaves = l.root.leaves();
        let labels: Vec<_> = leaves.iter().map(|l| l.label()).collect();
        assert_eq!(labels, ["roadmap", "plan-selected", "plan-chat"]);
        let subs: Vec<_> = leaves.iter().map(|l| l.demo_sub()).collect();
        assert_eq!(subs, [Some("plan"), Some("plan-selected"), None]);
        assert_eq!(Kind::Plan.label(), "roadmap");
        assert_eq!(Kind::PlanChat.label(), "plan-chat");

        let area = layout::Area {
            x: 0,
            y: 0,
            w: 100,
            h: 50,
        };
        let got: Vec<_> = layout::place(&l.root, area)
            .into_iter()
            .map(|(_, a)| (a.x, a.y, a.w, a.h))
            .collect();
        assert_eq!(got, [(0, 0, 100, 36), (0, 36, 60, 14), (60, 36, 40, 14)]);
    }

    /// `pane list` JSON for rows of (label, id, tab).
    fn tabbed_panes(rows: &[(&str, &str, &str)]) -> String {
        let p: Vec<String> = rows
            .iter()
            .map(|(l, id, tab)| format!(r#"{{"label":"{l}","pane_id":"{id}","tab_id":"{tab}"}}"#))
            .collect();
        format!(r#"{{"result":{{"panes":[{}]}}}}"#, p.join(","))
    }

    #[test]
    fn f149_up_replaces_the_plan_pane_of_the_plan_tab_by_the_three_panes() {
        const TABS: &str = r#"{"result":{"tabs":[{"label":"board","number":1,"tab_id":"w2:t1","workspace_id":"w2"},{"label":"plan","number":3,"tab_id":"w2:t3","workspace_id":"w2"},{"label":"data","number":4,"tab_id":"w2:t4","workspace_id":"w2"}]}}"#;
        let others = [
            ("board", "w2:p1", "w2:t1"),
            ("inbox", "w2:p5", "w2:t1"),
            ("chat", "w2:p2", "w2:t1"),
            ("steps", "w2:p3", "w2:t1"),
            ("prs", "w2:p4", "w2:t1"),
            ("cost", "w2:p8", "w2:t4"),
            ("db", "w2:p18", "w2:t4"),
        ];
        let up = |name: &str, plan: &[(&str, &str, &str)]| {
            let root = tmp(name);
            let mut rows = others.to_vec();
            rows.extend_from_slice(plan);
            let f = fake(&root, WORKSPACES, &tabbed_panes(&rows), true);
            std::fs::write(root.join("tabs.json"), TABS).unwrap();
            // Should `up` open a tab, it has a pane of its own.
            rows.push(("", "w2:p20", "w2:t2"));
            std::fs::write(root.join("after-create-panes.json"), tabbed_panes(&rows)).unwrap();
            for (pane, c) in [
                ("w2:p1", "/bin/b42 board"),
                ("w2:p5", "/bin/b42 inbox"),
                ("w2:p2", "claude"),
                ("w2:p3", "/bin/b42 steps"),
                ("w2:p4", "/bin/b42 prs"),
                ("w2:p8", "/bin/b42 cost"),
                ("w2:p18", "/bin/b42 db"),
                ("w2:p6", "/bin/b42 plan"),
                ("w2:p7", "claude"),
            ] {
                proc(&f, &root, pane, c);
            }
            layout::up_existing(&f.herdr, "w2", &opts()).unwrap();
            tail(&f)
        };

        // The old tree in the tab `plan`, with its chat.
        let t = up(
            "f149-replace",
            &[("plan", "w2:p6", "w2:t3"), ("plan-chat", "w2:p7", "w2:t3")],
        );
        let mut closed: Vec<&str> = t
            .iter()
            .filter_map(|c| c.strip_prefix("pane close "))
            .collect();
        closed.sort_unstable();
        assert_eq!(closed, ["w2:p6", "w2:p7"], "{t:?}");
        let renamed = |label: &str| {
            let ids: Vec<&str> = t
                .iter()
                .filter_map(|c| c.strip_prefix("pane rename "))
                .filter_map(|c| c.strip_suffix(&format!(" {label}")))
                .collect();
            assert_eq!(ids.len(), 1, "one pane {label}: {t:?}");
            ids[0].to_owned()
        };
        renamed("plan-chat");
        for (label, sub) in [("roadmap", "plan"), ("plan-selected", "plan-selected")] {
            let run = format!("pane run {} '/bin/b42' {sub}", renamed(label));
            assert!(t.contains(&run), "{run:?}: {t:?}");
        }
        assert!(
            t.iter().any(|c| c.starts_with("pane split ")
                && c.ends_with("--direction down --ratio 0.72 --no-focus")),
            "{t:?}"
        );
        assert!(
            t.iter().any(|c| c.starts_with("pane split ")
                && c.ends_with("--direction right --ratio 0.6 --cwd /src/bureau42 --no-focus")),
            "{t:?}"
        );

        // A `plan` pane elsewhere is left as it is.
        let t = up(
            "f149-elsewhere",
            &[("plan", "w2:p6", "w2:t1"), ("plan-chat", "w2:p7", "w2:t1")],
        );
        assert!(!t.iter().any(|c| c.starts_with("pane close")), "{t:?}");
        assert!(!t.iter().any(|c| c.starts_with("pane split")), "{t:?}");

        // Panes the owner closed stay closed.
        let t = up("f149-closed", &[]);
        assert!(!t.iter().any(|c| c.starts_with("tab create")), "{t:?}");
        assert!(!t.iter().any(|c| c.starts_with("pane split")), "{t:?}");
    }

    #[test]
    fn processes_are_read_from_cmdline_or_argv() {
        let c = r#"{"result":{"process_info":{"foreground_processes":[{"cmdline":"b42 inbox"},{"argv":["/x/b42","board"]}]}}}"#;
        let p = layout::parse_processes(c).unwrap();
        assert!(Kind::Inbox.is_running(&p[0]) && !Kind::Board.is_running(&p[0]));
        assert!(Kind::Board.is_running(&p[1]));
        let plan = ["/bin/b42".to_owned(), "plan".to_owned()];
        assert!(Kind::Plan.is_running(&plan) && !Kind::Steps.is_running(&plan));
        assert!(Kind::PlanChat.is_running(&["claude".to_owned()]));
        let cost = ["/bin/b42".to_owned(), "cost".to_owned()];
        assert!(Kind::Cost.is_running(&cost) && !Kind::Db.is_running(&cost));
        assert!(Kind::Db.is_running(&["b42".to_owned(), "db".to_owned()]));
        assert!(!Kind::Chat.is_running(&["/bin/sh".to_owned()]));
        assert!(Kind::Chat.is_running(&["node".to_owned(), "/u/bin/claude".to_owned()]));
    }

    #[test]
    fn without_a_running_herdr_nothing_happens() {
        let root = tmp("u7-down");
        let f = fake(&root, WORKSPACES, &panes_json(&ALL), false);
        assert!(layout::ensure(&f.herdr, &opts()).unwrap().is_empty());
        assert!(f.calls().is_empty());
    }
}

#[tokio::test]
async fn sys29_sync_closes_the_pane_of_a_run_ended_11_minutes_ago_not_9_and_not_a_running_one() {
    let db = test_db().await;
    let (old, fresh, live) = (
        db.run(Some(11)).await,
        db.run(Some(9)).await,
        db.run(None).await,
    );
    let root = tmp("sync");
    let pane = |id: &str, run: i64| {
        format!(r#"{{"pane_id":"{id}","label":"run-{run}","tab_id":"w2:t2"}}"#)
    };
    let panes_json = format!(
        r#"{{"result":{{"panes":[{{"pane_id":"w2:p1","label":"b42d","tab_id":"w2:t1"}},{},{},{}]}}}}"#,
        pane("w2:p20", old),
        pane("w2:p21", fresh),
        pane("w2:p22", live)
    );
    let f = fake(&root, WORKSPACES, &panes_json, true);
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    let follow = |run: i64| {
        format!(
            r#"{{"result":{{"process_info":{{"foreground_processes":[{{"argv":["/bin/b42","step","follow","{run}"]}}]}}}}}}"#
        )
    };
    std::fs::write(root.join("proc-w2:p22.json"), follow(live)).unwrap();
    let opened = panes::sync(&f.herdr, &db.pool, Path::new("/bin/b42"))
        .await
        .unwrap();
    assert!(opened.is_empty());
    let closed: Vec<String> = tails(&f)
        .into_iter()
        .filter(|c| c.starts_with("pane close"))
        .collect();
    assert_eq!(closed, vec!["pane close w2:p20"]);
}

#[test]
fn sys29_a_created_tab_is_found_by_listing_when_its_answer_has_no_id() {
    assert_eq!(
        panes::parse_created_tab(r#"{"result":{"tab":{"tab_id":"w2:t2"}}}"#).as_deref(),
        Some("w2:t2")
    );
    assert_eq!(
        panes::parse_created_tab(r#"{"result":{"tab_id":"w2:t2"}}"#).as_deref(),
        Some("w2:t2")
    );
    assert_eq!(panes::parse_created_tab(r#"{"result":{}}"#), None);
    assert_eq!(panes::parse_created_tab("nope"), None);
}

#[test]
fn u8_an_interactive_run_pane_gets_the_attach_command_a_headless_one_the_follow_command() {
    let root = tmp("u8attach");
    let f = fake(&root, WORKSPACES, PANES, true);
    std::fs::write(root.join("after-create-panes.json"), PANES_NEW_TAB).unwrap();
    std::fs::write(root.join("after-create-tabs.json"), TABS_WITH_RUNS).unwrap();
    let opened =
        panes::ensure_run_panes_for(&f.herdr, &[8], &[], &[8], Path::new("/bin/b42")).unwrap();
    assert_eq!(opened, vec![8]);
    let runs: Vec<String> = tails(&f)
        .into_iter()
        .filter(|c| c.starts_with("pane run"))
        .collect();
    assert_eq!(runs.len(), 1);
    assert!(
        runs[0].contains("docker attach --detach-keys=ctrl-] b42-run-8"),
        "{runs:?}"
    );
    assert!(!runs[0].contains("step follow"));
    assert_eq!(
        panes::pane_command(Path::new("/bin/b42"), 8, false),
        "'/bin/b42' step follow 8"
    );
    assert!(panes::pane_command(Path::new("/bin/b42"), 8, true).contains("docker attach"));
}

#[test]
fn u8_attach_is_recognised_in_a_restored_pane() {
    let a = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert!(panes::is_attach(
        &a(&["docker", "attach", "--detach-keys=ctrl-]", "b42-run-8"]),
        8
    ));
    assert!(!panes::is_attach(&a(&["docker", "attach", "b42-run-9"]), 8));
    assert!(!panes::is_attach(&a(&["zsh"]), 8));
}

fn layout_json(rows: &[(&str, u32, u32)]) -> String {
    let panes: Vec<String> = rows
        .iter()
        .map(|(id, w, h)| {
            format!(
                r#"{{"pane_id":"{id}","focused":false,"rect":{{"x":0,"y":0,"width":{w},"height":{h}}}}}"#
            )
        })
        .collect();
    format!(
        r#"{{"result":{{"type":"pane_layout","layout":{{"panes":[{}],"splits":[]}}}}}}"#,
        panes.join(",")
    )
}

fn split_target(layout: Option<&[(&str, u32, u32)]>, name: &str) -> Vec<String> {
    let root = tmp(name);
    let panes_json = r#"{"result":{"panes":[{"pane_id":"w2:p1","label":"b42d","tab_id":"w2:t1"},{"pane_id":"w2:p20","label":"run-4","tab_id":"w2:t2"},{"pane_id":"w2:p21","label":"run-5","tab_id":"w2:t2"},{"pane_id":"w2:p22","label":"run-6","tab_id":"w2:t2"}]}}"#;
    let f = fake(&root, WORKSPACES, panes_json, true);
    std::fs::write(root.join("tabs.json"), TABS_WITH_RUNS).unwrap();
    if let Some(l) = layout {
        std::fs::write(root.join("layout.json"), layout_json(l)).unwrap();
    }
    for (p, r) in [("w2:p20", 4), ("w2:p21", 5), ("w2:p22", 6)] {
        std::fs::write(
            root.join(format!("proc-{p}.json")),
            format!(
                r#"{{"result":{{"process_info":{{"foreground_processes":[{{"argv":["/bin/b42","step","follow","{r}"]}}]}}}}}}"#
            ),
        )
        .unwrap();
    }
    panes::ensure_run_panes(&f.herdr, &[4, 5, 6, 9], &[], Path::new("b42")).unwrap();
    tails(&f)
        .into_iter()
        .filter(|c| c.starts_with("pane split"))
        .collect()
}

#[test]
fn runs_layout_a_new_run_pane_splits_the_largest_run_pane() {
    let t = split_target(
        Some(&[
            ("w2:p20", 100, 10),
            ("w2:p21", 100, 30),
            ("w2:p22", 100, 20),
        ]),
        "largest",
    );
    assert_eq!(t, vec!["pane split w2:p21 --direction down --no-focus"]);
}

#[test]
fn runs_layout_equal_areas_split_the_first_and_ignore_other_panes() {
    let t = split_target(
        Some(&[("w2:p1", 500, 500), ("w2:p20", 50, 10), ("w2:p21", 50, 10)]),
        "equal",
    );
    assert_eq!(t, vec!["pane split w2:p20 --direction down --no-focus"]);
}

#[test]
fn runs_layout_an_unreadable_layout_falls_back_to_the_last_run_pane() {
    let t = split_target(None, "nolayout");
    assert_eq!(t, vec!["pane split w2:p22 --direction down --no-focus"]);
}

#[test]
fn runs_layout_parses_the_herdr_pane_layout_answer() {
    let a = panes::parse_pane_areas(&layout_json(&[("a", 3, 4), ("b", 5, 6)])).unwrap();
    assert_eq!(a, vec![("a".to_owned(), 12), ("b".to_owned(), 30)]);
    assert!(panes::parse_pane_areas(r#"{"result":{}}"#).is_err());
}

#[test]
fn bug242_a_new_config_does_not_resume_agent_sessions() {
    let t = parsed(instance::CONFIG);
    assert_eq!(
        t["session"]["resume_agents_on_restore"].as_bool(),
        Some(false)
    );
}

fn resume_migration(name: &str, old: &str) -> (bool, String, Herdr) {
    let h = Herdr::at(&tmp(name)).unwrap();
    std::fs::create_dir_all(h.config_file().parent().unwrap()).unwrap();
    std::fs::write(h.config_file(), old).unwrap();
    let changed = instance::add_no_resume_if_missing(&h).unwrap();
    let text = std::fs::read_to_string(h.config_file()).unwrap();
    (changed, text, h)
}

#[test]
fn bug242_an_old_config_gets_the_resume_turned_off_and_keeps_its_lines() {
    for (name, old) in [
        ("resume-none", "# mine\n[ui.toast]\ndelivery = \"herdr\"\n"),
        (
            "resume-table",
            "# mine\n[session]\nother = 1\n\n[ui.toast]\n",
        ),
    ] {
        let (changed, text, h) = resume_migration(name, old);
        assert!(changed, "{name}");
        assert_eq!(
            parsed(&text)["session"]["resume_agents_on_restore"].as_bool(),
            Some(false),
            "{name}: {text}"
        );
        for line in old.lines() {
            assert!(text.lines().any(|l| l == line), "{name}: {line}: {text}");
        }
        assert!(!instance::add_no_resume_if_missing(&h).unwrap(), "{name}");
        assert_eq!(std::fs::read_to_string(h.config_file()).unwrap(), text);
    }
}

#[test]
fn bug242_a_resume_value_the_owner_set_and_a_file_that_would_not_parse_stay() {
    for (name, old) in [
        (
            "resume-true",
            "[session]\nresume_agents_on_restore = true\n",
        ),
        ("resume-inline", "session = { other = 1 }\n"),
        ("resume-broken", "[session\n"),
    ] {
        let (changed, text, _) = resume_migration(name, old);
        assert!(!changed, "{name}");
        assert_eq!(text, old, "{name}");
    }
}
