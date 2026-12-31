//! Bug #318: every pane kept a pool of 10 connections and none said who it is. The panes of
//! `b42 up` and of the feature workspaces run here as real processes on a terminal of their
//! own, against a database of their own, and `pg_stat_activity` is counted per
//! `application_name`.
//!
//! `ASSUMPTION`: a pane is called like its command without `--repo` (`b42 board`,
//! `b42 feature 1 --spec`, `b42 step follow 1`), after the examples of the issue.
//! `ASSUMPTION`: closing a herdr workspace hangs up the terminals of its panes.

use b42_testdb::{TestSchema, URL_ENV};
use sqlx::{Connection, Executor, PgConnection};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A database of its own, so that every connection to it is one of this test's.
struct Db {
    admin: String,
    name: String,
    url: String,
    home: PathBuf,
}

impl Db {
    async fn new(tag: &str) -> Db {
        // For its refusal of a live database.
        drop(TestSchema::create("bug318").await);
        let admin = std::env::var(URL_ENV).unwrap();
        let name = format!("bug318_{tag}_{}", std::process::id());
        let mut c = PgConnection::connect(&admin).await.unwrap();
        c.execute(format!("create database {name}").as_str())
            .await
            .unwrap();
        c.close().await.unwrap();
        let (base, query) = match admin.split_once('?') {
            Some((b, q)) => (b, format!("?{q}")),
            None => (admin.as_str(), String::new()),
        };
        let (server, _) = base.rsplit_once('/').unwrap();
        let url = format!("{server}/{name}{query}");
        let home = std::env::temp_dir().join(&name);
        std::fs::create_dir_all(&home).unwrap();
        Db {
            admin,
            name,
            url,
            home,
        }
    }

    /// One repository, `features` building features (issues 1..) and one running step run.
    async fn seed(&self, features: i32) -> i64 {
        let pool = b42_store::connect(&self.url).await.unwrap();
        b42_store::migrate(&pool).await.unwrap();
        let repo: i64 = sqlx::query_scalar(
            "insert into repos (name, github) values ('demo', 'o/demo') returning id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        for n in 1..=features {
            sqlx::query(
                "insert into features (repo_id, issue_number, title, state) \
                 values ($1, $2, 'f', 'building')",
            )
            .bind(repo)
            .bind(n)
            .execute(&pool)
            .await
            .unwrap();
        }
        let run: i64 = sqlx::query_scalar(
            "insert into step_runs (feature_id, step, input_hash, status) \
             select min(id), 'build', 'h', 'running' from features returning id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        pool.close().await;
        self.wait_for(Duration::from_secs(10), |n| n == 0).await;
        run
    }

    /// The connections to this database, per `application_name`.
    async fn connections(&self) -> BTreeMap<String, i64> {
        let mut c = PgConnection::connect(&self.admin).await.unwrap();
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "select coalesce(application_name, ''), count(*) from pg_stat_activity \
             where datname = $1 and backend_type = 'client backend' group by 1",
        )
        .bind(&self.name)
        .fetch_all(&mut c)
        .await
        .unwrap();
        c.close().await.unwrap();
        rows.into_iter().collect()
    }

    /// Wait until the number of connections satisfies `done`, at most `limit`.
    async fn wait_for(&self, limit: Duration, done: impl Fn(i64) -> bool) {
        let start = Instant::now();
        while !done(self.connections().await.values().sum()) && start.elapsed() < limit {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        let (admin, name) = (self.admin.clone(), self.name.clone());
        let dropped = std::thread::spawn(move || {
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                let mut c = PgConnection::connect(&admin).await?;
                c.execute(format!("drop database {name} with (force)").as_str())
                    .await?;
                c.close().await
            })
        })
        .join();
        if !matches!(dropped, Ok(Ok(()))) {
            eprintln!("database {} was not dropped: {dropped:?}", self.name);
        }
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// A `b42` process on its own terminal, as in a herdr pane.
struct Pane {
    name: String,
    child: Child,
    /// The other end of its terminal; `None` once the pane is closed.
    terminal: Option<File>,
}

impl Pane {
    fn open(db: &Db, args: &[&str], repo: bool) -> Pane {
        let (mut master, mut slave) = (0, 0);
        let mut size = libc::winsize {
            ws_row: 40,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: openpty writes two new descriptors, which are owned from here on.
        let (master, slave) = unsafe {
            let r = libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                // `*mut` on macOS, `*const` on Linux: a raw pointer fits both.
                std::ptr::addr_of_mut!(size),
            );
            assert_eq!(r, 0, "openpty: {}", std::io::Error::last_os_error());
            (File::from_raw_fd(master), File::from_raw_fd(slave))
        };
        // No other pane may inherit these, or closing this one would not hang it up.
        // SAFETY: plain flag changes on descriptors this function owns.
        unsafe {
            libc::fcntl(master.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(slave.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(master.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK);
        }
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_b42"));
        cmd.args(args);
        if repo {
            cmd.args(["--repo", "o/demo"]);
        }
        cmd.env_clear()
            .env("B42_DATABASE_URL", &db.url)
            .env("HOME", &db.home)
            .env("B42_HOME", &db.home)
            .env("TERM", "xterm-256color")
            .stdin(Stdio::from(slave.try_clone().unwrap()))
            .stdout(Stdio::from(slave.try_clone().unwrap()))
            .stderr(Stdio::from(slave));
        // SAFETY: setsid and ioctl are async-signal-safe.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Pane {
            name: format!("b42 {}", args.join(" ")),
            child: cmd.spawn().unwrap(),
            terminal: Some(master),
        }
    }

    /// Take what the pane drew, so that it never blocks on a full terminal.
    fn drain(&mut self) {
        let mut buf = [0; 4096];
        if let Some(t) = &mut self.terminal {
            while matches!(t.read(&mut buf), Ok(n) if n > 0) {}
        }
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        // macOS: a pane does not finish exiting while its output is unread (#354).
        self.terminal = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Let every pane connect and refresh three times.
async fn settle(db: &Db, panes: &mut [Pane]) {
    let start = Instant::now();
    let mut connected = None;
    loop {
        panes.iter_mut().for_each(Pane::drain);
        let n: i64 = db.connections().await.values().sum();
        if n >= panes.len() as i64 {
            connected.get_or_insert_with(Instant::now);
        }
        if connected.is_some_and(|c| c.elapsed() > Duration::from_secs(7)) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(40),
            "{n} connections for {} panes",
            panes.len()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    for p in panes {
        let status = p.child.try_wait().unwrap();
        assert!(status.is_none(), "{} ended: {status:?}", p.name);
    }
}

fn one_each(panes: &[Pane]) -> BTreeMap<String, i64> {
    panes.iter().map(|p| (p.name.clone(), 1)).collect()
}

/// The panes of the feature workspace of feature `n`: rail and spec.
fn workspace(db: &Db, n: &str) -> [Pane; 2] {
    [
        Pane::open(db, &["feature", n], true),
        Pane::open(db, &["feature", n, "--spec"], true),
    ]
}

/// Bug #354, on Linux. `ASSUMPTION`: on macOS a session leader does not finish exiting while its
/// terminal holds output that nobody read, so a blocking wait for it never returns. Linux does
/// not do that, so this `waitpid`, which stands in front of the one of libc, looks for that state
/// and notes it instead of hanging.
#[cfg(target_os = "linux")]
mod as_on_macos {
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::SeqCst};

    static PID: AtomicI32 = AtomicI32::new(0);
    static TERMINAL: AtomicI32 = AtomicI32::new(-1);
    pub static WOULD_HANG: AtomicBool = AtomicBool::new(false);

    /// Watch the waits for `pid`, whose terminal has its other end at `terminal`.
    pub fn watch(pid: u32, terminal: i32) {
        TERMINAL.store(terminal, SeqCst);
        PID.store(pid as i32, SeqCst);
    }

    /// Whether `terminal` is open and has output to read within `ms` milliseconds.
    pub fn unread(terminal: i32, ms: i32) -> bool {
        let mut fd = libc::pollfd {
            fd: terminal,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd; a closed descriptor only sets POLLNVAL.
        let n = unsafe { libc::poll(&mut fd, 1, ms) };
        n == 1 && fd.revents & libc::POLLIN != 0
    }

    /// # Safety
    /// As `waitpid(2)`.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn waitpid(
        pid: libc::pid_t,
        status: *mut libc::c_int,
        options: libc::c_int,
    ) -> libc::pid_t {
        if pid == PID.load(SeqCst)
            && options & libc::WNOHANG == 0
            && unread(TERMINAL.load(SeqCst), 0)
        {
            WOULD_HANG.store(true, SeqCst);
        }
        let usage = std::ptr::null_mut::<libc::rusage>();
        // SAFETY: the arguments of the caller, passed on to the kernel.
        unsafe { libc::syscall(libc::SYS_wait4, pid, status, options, usage) as libc::pid_t }
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn bug354_closing_a_pane_does_not_wait_while_its_output_is_unread() {
    use std::sync::atomic::Ordering::SeqCst;

    let db = Db::new("unread").await;
    db.seed(1).await;
    let pane = Pane::open(&db, &["board"], false);
    let terminal = pane.terminal.as_ref().unwrap().as_raw_fd();
    assert!(
        as_on_macos::unread(terminal, 20_000),
        "the pane drew nothing"
    );
    as_on_macos::watch(pane.child.id(), terminal);
    drop(pane);
    // A close that only polls with `try_wait` never blocks, and is fine too.
    assert!(
        !as_on_macos::WOULD_HANG.load(SeqCst),
        "waited for the pane while its terminal held unread output: this hangs on macOS"
    );
}

#[tokio::test]
async fn bug318_each_pane_of_the_full_layout_holds_one_named_connection() {
    let db = Db::new("layout").await;
    let run = db.seed(2).await.to_string();
    let mut panes: Vec<Pane> = [
        "board",
        "inbox",
        "steps",
        "prs",
        "plan",
        "plan-selected",
        "cost",
        "db",
    ]
    .iter()
    .map(|sub| Pane::open(&db, &[sub], false))
    .collect();
    panes.push(Pane::open(&db, &["step", "follow", &run], false));
    for n in ["1", "2"] {
        panes.extend(workspace(&db, n));
    }
    settle(&db, &mut panes).await;
    assert_eq!(db.connections().await, one_each(&panes));
}

/// Bug #375: an autovacuum worker is in `pg_stat_activity` with the database it cleans and
/// without an `application_name`. It is no connection of a pane, so it must not be counted.
/// One is made to start at once and to stay: the server looks every second instead of every
/// minute (reset before the assertion), and the table it cleans makes it sleep.
#[tokio::test]
async fn bug375_an_autovacuum_worker_is_not_counted_as_a_connection() {
    let db = Db::new("vacuum").await;
    let mut c = PgConnection::connect(&db.url).await.unwrap();
    for sql in [
        "create table t (n int) with (autovacuum_vacuum_threshold = 0, \
         autovacuum_vacuum_scale_factor = 0, autovacuum_vacuum_cost_delay = 100, \
         autovacuum_vacuum_cost_limit = 1)",
        "insert into t select generate_series(1, 100000)",
        "delete from t",
    ] {
        c.execute(sql).await.unwrap();
    }
    c.close().await.unwrap();

    let mut admin = PgConnection::connect(&db.admin).await.unwrap();
    for sql in [
        "alter system set autovacuum_naptime = '1s'",
        "select pg_reload_conf()",
    ] {
        admin.execute(sql).await.unwrap();
    }
    let start = Instant::now();
    let mut seen = false;
    while !seen && start.elapsed() < Duration::from_secs(30) {
        tokio::time::sleep(Duration::from_millis(100)).await;
        seen = sqlx::query_scalar(
            "select exists (select from pg_stat_activity \
             where datname = $1 and backend_type = 'autovacuum worker')",
        )
        .bind(&db.name)
        .fetch_one(&mut admin)
        .await
        .unwrap();
    }
    let counted = db.connections().await;
    for sql in [
        "alter system reset autovacuum_naptime",
        "select pg_reload_conf()",
    ] {
        admin.execute(sql).await.unwrap();
    }
    admin.close().await.unwrap();

    assert!(seen, "no autovacuum worker came");
    assert_eq!(counted, BTreeMap::new());
}

#[tokio::test]
async fn bug318_closing_a_feature_workspace_closes_the_connections_of_its_panes() {
    let db = Db::new("close").await;
    db.seed(1).await;
    let mut panes = workspace(&db, "1");
    settle(&db, &mut panes).await;
    assert_eq!(db.connections().await, one_each(&panes));

    for p in &mut panes {
        p.terminal = None;
    }
    db.wait_for(b42_board::tui::REFRESH, |n| n == 0).await;
    assert_eq!(db.connections().await, BTreeMap::new());
    for p in &mut panes {
        let status = p.child.try_wait().unwrap();
        assert!(status.is_some(), "{} still runs", p.name);
    }
}
