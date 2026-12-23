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
            label: Some("run-7".into())
        }
    );
    assert_eq!(panes::missing_runs(&[7, 8, 9], &panes), vec![8, 9]);
    assert_eq!(
        panes::parse_workspace_id(WORKSPACES, "bureau").unwrap(),
        Some("w2".into())
    );
    assert_eq!(panes::parse_workspace_id(WORKSPACES, "nope").unwrap(), None);
}

#[test]
fn a_missing_pane_is_opened_with_the_follow_command_and_only_that_one() {
    let root = tmp("open");
    let f = fake(&root, WORKSPACES, PANES, true);
    let opened = panes::ensure_run_panes(&f.herdr, &[7, 8], Path::new("/bin/b42")).unwrap();
    assert_eq!(opened, vec![8]);
    let calls = f.calls();
    let xdg = f.herdr.dir().display().to_string();
    assert!(calls.iter().all(|c| c.starts_with(&format!("XDG={xdg} "))));
    let tail: Vec<&str> = calls
        .iter()
        .map(|c| c.split(" :: ").nth(1).unwrap())
        .collect();
    assert_eq!(
        tail,
        vec![
            "workspace list",
            "workspace list",
            "pane list --workspace w2",
            "pane process-info --pane w2:p2",
            "pane split w2:p1 --direction down --no-focus",
            "pane rename w1:p9 run-8",
            "pane run w1:p9 '/bin/b42' step follow 8",
        ]
    );
}

#[test]
fn all_panes_present_opens_nothing() {
    let root = tmp("present");
    let f = fake(&root, WORKSPACES, PANES, true);
    assert!(
        panes::ensure_run_panes(&f.herdr, &[7], Path::new("b42"))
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
        panes::ensure_run_panes(&f.herdr, &[7, 8], Path::new("b42"))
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
        panes::ensure_run_panes(&f.herdr, &[8], Path::new("b42"))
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
    let d = panes::parse_foreground(&info(r#"["/x/release/b42d"]"#)).unwrap();
    let f = panes::parse_foreground(&info(r#"["/x/b42","step","follow","7"]"#)).unwrap();
    assert!(!panes::is_daemon(&sh[0]) && panes::is_daemon(&d[0]));
    assert!(panes::is_follow(&f[0], 7) && !panes::is_follow(&f[0], 8));
    assert!(!panes::is_follow(&sh[0], 7) && !panes::is_follow(&d[0], 7));
}
