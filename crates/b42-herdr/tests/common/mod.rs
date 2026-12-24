#![allow(dead_code)]
//! A fake `herdr` script that logs its environment and arguments and answers
//! from fixtures, so no real herdr runs.

use b42_herdr::Herdr;
use std::path::{Path, PathBuf};

pub struct Fake {
    pub herdr: Herdr,
    pub log: PathBuf,
}

pub fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("b42-herdr-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `workspaces` and `panes` are the JSON the script prints for
/// `workspace list` and `pane list`; `up` makes the socket file exist, and
/// `workspace list` fail when it does not.
pub fn fake(root: &Path, workspaces: &str, panes: &str, up: bool) -> Fake {
    let home = root.join("home");
    let herdr = Herdr::at(&home).unwrap();
    std::fs::create_dir_all(herdr.dir().join("herdr")).unwrap();
    if up {
        std::fs::write(herdr.socket(), "").unwrap();
    }
    std::fs::write(root.join("ws.json"), workspaces).unwrap();
    std::fs::write(root.join("panes.json"), panes).unwrap();
    let log = root.join("calls.log");
    let script = format!(
        r#"#!/bin/sh
echo "XDG=$XDG_CONFIG_HOME SOCK=${{HERDR_SOCKET_PATH-unset}} PANE=${{HERDR_PANE_ID-unset}} :: $*" >> "{log}"
case "$1 $2" in
  "workspace list") cat "{ws}" ;;
  "pane list") cat "{panes}" ;;
  "pane split") n=$(cat "{root}/n" 2>/dev/null || echo 9); echo $((n+1)) > "{root}/n"; echo "{{\"result\":{{\"pane\":{{\"pane_id\":\"w1:p$n\"}}}}}}" ;;
  "tab list") cat "{root}/tabs.json" 2>/dev/null || echo '{{"result":{{"tabs":[{{"label":"1","number":1,"pane_count":2,"tab_id":"w2:t1","workspace_id":"w2"}}]}}}}' ;;
  "pane process-info") cat "{root}/proc-$4.json" 2>/dev/null || echo '{{"result":{{}}}}' ;;
  *) echo '{{"result":{{}}}}' ;;
esac
"#,
        log = log.display(),
        ws = root.join("ws.json").display(),
        panes = root.join("panes.json").display(),
        root = root.display(),
    );
    let bin = root.join("herdr");
    std::fs::write(&bin, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    Fake {
        herdr: herdr.with_bin(bin),
        log,
    }
}

impl Fake {
    pub fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

pub const WORKSPACES: &str = r#"{"id":"cli:workspace:list","result":{"type":"workspace_list","workspaces":[{"label":"other","workspace_id":"w1"},{"label":"bureau","workspace_id":"w2"}]}}"#;

pub const PANES: &str = r#"{"id":"cli:pane:list","result":{"type":"pane_list","panes":[{"pane_id":"w2:p1","label":"b42d"},{"pane_id":"w2:p2","label":"run-7"},{"pane_id":"w2:p3"}]}}"#;
