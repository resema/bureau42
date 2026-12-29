//! Bug #242 against a real herdr, in a throwaway `XDG_CONFIG_HOME`: a daemon pane with a saved
//! agent session comes back after a restart with no client attached. Every herdr call goes
//! through [`Herdr`], which removes the `HERDR_*` variables.

use b42_herdr::Herdr;
use b42_herdr::instance::{self, UpOpts};
use b42_herdr::panes::{self, DAEMON_LABEL, Holds, Pane, WORKSPACE};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const SESSION: &str = "0b42b242-0000-4000-8000-000000000242";

/// A home of its own, short enough for a unix socket path; the server is stopped at the end.
struct Instance {
    root: PathBuf,
    herdr: Herdr,
}

impl Instance {
    fn new(name: &str) -> Instance {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("b42r-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(root.join("user")).unwrap();
        // A `b42` whose `supervise` waits for good and whose argv says it is the daemon: bash
        // under that name, which finds the script `supervise` on `PATH`. Every other
        // subcommand ends at once. `claude` is a stand-in, so no real agent runs.
        std::os::unix::fs::symlink("/bin/bash", bin.join("b42")).unwrap();
        for (file, text) in [
            ("supervise", "while :; do sleep 9999; done\n"),
            ("claude", "#!/bin/sh\nexec sleep 9999\n"),
        ] {
            std::fs::write(bin.join(file), text).unwrap();
            std::fs::set_permissions(bin.join(file), std::fs::Permissions::from_mode(0o755))
                .unwrap();
        }
        // The panes get the server's environment: a `HOME` of its own keeps them off the
        // owner's shell and agent settings.
        let herdr = Herdr::at(&root.join("h"))
            .unwrap()
            .with_env("HOME", &root.join("user").display().to_string());
        Instance { root, herdr }
    }

    fn up(&self) -> anyhow::Result<instance::UpReport> {
        instance::up(
            &self.herdr,
            &UpOpts {
                b42: self.root.join("bin/b42"),
                bin_dir: Some(self.root.join("bin")),
                database_url: None,
                home: self.root.join("h"),
            },
        )
    }

    fn down(&self) {
        assert!(instance::down(&self.herdr).unwrap());
        wait_for("the server to stop", || !self.herdr.running());
    }

    fn panes(&self) -> Vec<Pane> {
        let ws = panes::workspace_id(&self.herdr, WORKSPACE)
            .unwrap()
            .unwrap();
        panes::list_panes(&self.herdr, &ws).unwrap()
    }

    fn daemon_pane(&self) -> String {
        let panes = self.panes();
        let p = panes
            .iter()
            .find(|p| p.label.as_deref() == Some(DAEMON_LABEL));
        p.expect("no daemon pane").id.clone()
    }

    fn wait_for_daemon(&self, pane: &str) {
        wait_for("the daemon in its pane", || {
            panes::holds(&self.herdr, pane).is_ok_and(|h| h == Holds::Daemon)
        });
    }

    fn saved(&self) -> String {
        std::fs::read_to_string(self.herdr.dir().join("herdr/session.json")).unwrap_or_default()
    }

    /// The panes herdr's log says it gave a terminal only after it was done restoring: the ones
    /// it deferred.
    fn deferred_spawns(&self) -> usize {
        let log = std::fs::read_to_string(self.herdr.dir().join("herdr/herdr-server.log")).unwrap();
        let (_, after) = log.rsplit_once("session restore evaluated").unwrap();
        after.matches("spawning pane terminal").count()
    }

    /// Bring it up, give the daemon pane a saved Claude session the way herdr's hook does, and
    /// stop it.
    fn up_with_a_saved_agent_session_then_down(&self) {
        self.up().unwrap();
        let pane = self.daemon_pane();
        self.wait_for_daemon(&pane);
        // Source `herdr:claude` with the session id, as herdr's hook reports it: herdr itself
        // knows how to resume it.
        let mut report = vec!["pane", "report-agent-session", &pane];
        report.extend(["--source", "herdr:claude", "--agent", "claude"]);
        report.extend(["--agent-session-id", SESSION]);
        self.herdr.run(&report).unwrap();
        wait_for("the session to be saved", || self.saved().contains(SESSION));
        self.down();
        assert!(self.saved().contains(SESSION), "{}", self.saved());
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = instance::down(&self.herdr);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn process_info(h: &Herdr, pane: &str) -> anyhow::Result<String> {
    h.run(&["pane", "process-info", "--pane", pane])
}

#[test]
#[ignore = "needs a real herdr 0.9.5 on PATH"]
fn bug242_after_a_restart_with_no_client_the_daemon_starts_in_a_pane_that_had_an_agent() {
    let i = Instance::new("fix");
    i.up_with_a_saved_agent_session_then_down();
    let report = i.up().unwrap();
    println!("second up: {report:?}");
    assert!(report.server_started && report.daemon_started, "{report:?}");
    let daemon = i.daemon_pane();
    i.wait_for_daemon(&daemon);
    let panes = i.panes();
    for p in &panes {
        process_info(&i.herdr, &p.id).unwrap_or_else(|e| panic!("{p:?}: {e:#}"));
    }
    println!(
        "daemon pane {daemon} holds the daemon; {} panes answer process-info",
        panes.len()
    );
    assert_eq!(i.deferred_spawns(), 0);
}

/// The same with herdr's resume left on: it shows that the test above catches the bug.
///
/// In this throwaway instance herdr 0.9.5 gave the deferred pane a terminal about 1.3 s after
/// the restore, with no client, and then resumed the agent in it; bureau42's own instance left
/// such panes without one until a client attached (bug #242). `ASSUMPTION`: why they differ is
/// not known. So the second `up` asks for under that time, and meets `pane_not_found`.
#[test]
#[ignore = "needs a real herdr 0.9.5 on PATH"]
fn bug242_with_resume_on_the_pane_with_an_agent_is_deferred_and_up_fails() {
    let mut i = Instance::new("bug");
    std::fs::create_dir_all(i.herdr.config_file().parent().unwrap()).unwrap();
    let config = instance::CONFIG.replace(
        "resume_agents_on_restore = false",
        "resume_agents_on_restore = true",
    );
    assert_ne!(config, instance::CONFIG);
    std::fs::write(i.herdr.config_file(), config).unwrap();
    i.up_with_a_saved_agent_session_then_down();
    i.herdr = i.herdr.clone().with_asks(3, Duration::from_millis(100));
    let e = format!("{:#}", i.up().unwrap_err());
    println!("second up with resume on: {e}");
    assert!(e.contains("pane_not_found"), "{e}");
    // Later the pane holds the resumed agent, not the daemon.
    let daemon = i.daemon_pane();
    wait_for("the deferred pane", || {
        process_info(&i.herdr, &daemon).is_ok()
    });
    let held = panes::holds(&i.herdr, &daemon).unwrap();
    println!("then the daemon pane holds: {held:?}");
    assert_ne!(held, Holds::Daemon);
    assert_eq!(i.deferred_spawns(), 1);
}
