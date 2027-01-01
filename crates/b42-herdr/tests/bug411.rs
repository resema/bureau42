//! Bug #411: `b42 up` from an agent shell starts herdr with that shell's
//! "no color" variables, and every pane inherits them.
//!
//! Keep this file at one test: it changes the environment of its process.

mod common;

use b42_herdr::instance::{self, UpOpts};
use common::*;
use std::os::unix::fs::PermissionsExt;

/// What turns color off. ASSUMPTION: besides `NO_COLOR`, an agent shell may
/// set `FORCE_COLOR=0` or `CLICOLOR=0`.
const COLOR_OFF: [(&str, &str); 3] = [("NO_COLOR", "1"), ("FORCE_COLOR", "0"), ("CLICOLOR", "0")];

#[test]
fn bug411_the_herdr_server_gets_no_variable_that_turns_color_off() {
    let root = tmp("bug411");
    let f = fake(&root, WORKSPACES, PANES, false);

    // In front of the fake: `server` records its environment, then "comes up".
    let seen = root.join("server.env");
    let bin = root.join("herdr-server");
    let script = format!(
        r#"#!/bin/sh
if [ "$1" = server ]; then
  env > "{seen}"
  : > "$XDG_CONFIG_HOME/herdr/herdr.sock"
  exit 0
fi
exec "{rest}" "$@"
"#,
        seen = seen.display(),
        rest = root.join("herdr").display(),
    );
    std::fs::write(&bin, script).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    for (name, value) in COLOR_OFF {
        // SAFETY: the only test of this process; no other thread runs.
        unsafe { std::env::set_var(name, value) };
    }
    let opts = UpOpts {
        b42: "/bin/b42".into(),
        bin_dir: None,
        database_url: None,
        home: root.join("home"),
    };
    // Only the server's environment matters here, not the rest of `up`.
    let _ = instance::up(&f.herdr.with_bin(bin), &opts);

    let env = std::fs::read_to_string(&seen).expect("`up` started no herdr server");
    let leaked: Vec<&str> = env
        .lines()
        .filter(|line| {
            COLOR_OFF
                .iter()
                .any(|(name, _)| line.split_once('=').is_some_and(|(k, _)| k == *name))
        })
        .collect();
    assert!(leaked.is_empty(), "the herdr server got {leaked:?}");
}
