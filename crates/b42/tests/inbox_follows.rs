//! Bug #158: the inbox pane follows the item selected in the bureau42 panel.
//!
//! Black box: `b42 board` and `b42 inbox` run as two processes in their own
//! pseudo-terminals, with the environment of two panes of one herdr instance.
//! herdr is a fake and `HOME` is a temp dir: the owner's herdr is not touched.

use b42_testdb::TestSchema;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const COLS: usize = 80;
const ROWS: usize = 30;

/// The visible text after the terminal output `out`: cursor moves and clears
/// are followed, styles are ignored.
fn screen(out: &[u8]) -> String {
    let mut cells = vec![[' '; COLS]; ROWS];
    let (mut x, mut y) = (0, 0);
    let text = String::from_utf8_lossy(out);
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.next() != Some('[') {
                continue;
            }
            let mut args = String::new();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    let mut n = args.split(';').map(|a| a.parse::<usize>().unwrap_or(1));
                    if c == 'H' {
                        y = n.next().unwrap_or(1) - 1;
                        x = n.next().unwrap_or(1) - 1;
                    } else if c == 'J' && args == "2" {
                        cells = vec![[' '; COLS]; ROWS];
                    }
                    break;
                }
                args.push(c);
            }
        } else if !c.is_control() && x < COLS && y < ROWS {
            cells[y][x] = c;
            x += 1;
        }
    }
    let lines: Vec<String> = cells.iter().map(|l| l.iter().collect()).collect();
    lines.join("\n")
}

/// One `b42` pane: a process on its own terminal.
struct Pane {
    child: Child,
    keys: File,
    out: Arc<Mutex<Vec<u8>>>,
}

impl Pane {
    fn start(mut command: Command) -> Pane {
        let (mut main, mut side) = (0, 0);
        let mut size = libc::winsize {
            ws_row: ROWS as u16,
            ws_col: COLS as u16,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: openpty fills the two descriptors, which are then owned here.
        let (main, side) = unsafe {
            let r = libc::openpty(
                &mut main,
                &mut side,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                // *const on Linux, *mut on macOS.
                std::ptr::addr_of_mut!(size),
            );
            assert_eq!(r, 0, "openpty");
            libc::fcntl(main, libc::F_SETFD, libc::FD_CLOEXEC);
            (OwnedFd::from_raw_fd(main), OwnedFd::from_raw_fd(side))
        };
        command
            .stdin(Stdio::from(side.try_clone().unwrap()))
            .stdout(Stdio::from(side.try_clone().unwrap()))
            .stderr(Stdio::from(side));
        // SAFETY: only async-signal-safe calls between fork and exec.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                libc::ioctl(0, libc::TIOCSCTTY as _, 0);
                Ok(())
            });
        }
        let child = command.spawn().unwrap();
        // Drop the parent's copies of the terminal, so reading ends with the child.
        drop(command);
        let keys = File::from(main);
        let mut from = keys.try_clone().unwrap();
        let out: Arc<Mutex<Vec<u8>>> = Arc::default();
        let to = out.clone();
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            while let Ok(n @ 1..) = from.read(&mut buf) {
                to.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        Pane { child, keys, out }
    }

    fn press(&mut self, key: &str) {
        self.keys.write_all(key.as_bytes()).unwrap();
    }

    /// Wait until the screen shows `want`; panics with the screen after `limit`.
    #[track_caller]
    fn shows(&self, want: &str, limit: Duration) {
        let start = Instant::now();
        loop {
            let now = screen(&self.out.lock().unwrap());
            if now.contains(want) {
                return;
            }
            assert!(
                start.elapsed() < limit,
                "no {want:?} on the screen after {limit:?}:\n{now}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `b42 <args>` as herdr starts it in pane `pane` of bureau42's instance.
fn b42(root: &Path, url: &str, pane: &str, args: &[&str]) -> Command {
    let home = root.join("b42");
    let fake = root.join("bin/herdr");
    let path = std::env::var("PATH").unwrap_or_default();
    let mut c = Command::new(env!("CARGO_BIN_EXE_b42"));
    c.args(args);
    for v in b42_herdr::HERDR_VARS {
        c.env_remove(v);
    }
    c.env("B42_DATABASE_URL", url)
        .env("B42_HOME", &home)
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", home.join("herdr"))
        .env("PATH", format!("{}:{path}", root.join("bin").display()))
        .env("TERM", "xterm-256color")
        .env("HERDR_ENV", "1")
        .env("HERDR_BIN_PATH", fake)
        .env("HERDR_SOCKET_PATH", home.join("herdr/herdr/herdr.sock"))
        .env("HERDR_WORKSPACE_ID", "w1")
        .env("HERDR_TAB_ID", "w1:t1")
        .env("HERDR_PANE_ID", pane);
    c
}

#[tokio::test(flavor = "multi_thread")]
async fn bug158_moving_in_the_panel_shows_that_item_in_the_inbox_pane() {
    let schema = TestSchema::create("follow").await;
    let url = schema.url.clone();
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::create_dir_all(root.join("b42/herdr/herdr")).unwrap();
    let fake = root.join("bin/herdr");
    fs::write(&fake, "#!/bin/sh\necho '{}'\n").unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();

    let run = |args: &[&str]| {
        let out = b42(root, &url, "w1:p0", args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
    };
    run(&["migrate"]);
    for (kind, subject, title, option) in [
        ("intent", "F-1", "gift wrapping", "approve"),
        ("exception", "F-2", "totals are wrong", "retry"),
    ] {
        run(&[
            "inbox",
            "add",
            "--kind",
            kind,
            "--subject",
            subject,
            "--title",
            title,
            "--option",
            option,
            "--option",
            "drop",
        ]);
    }

    let mut panel = Pane::start(b42(root, &url, "w1:p1", &["board"]));
    let inbox = Pane::start(b42(root, &url, "w1:p2", &["inbox"]));
    let startup = Duration::from_secs(30);
    panel.shows("totals are wrong", startup);
    inbox.shows("gift wrapping", startup);

    panel.press("j");
    // "within a second"
    inbox.shows("totals are wrong", Duration::from_secs(1));
    drop(schema);
}
