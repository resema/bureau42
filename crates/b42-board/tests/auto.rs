//! F179 story `board`: the board shows auto mode, switches it with `a` and lists on off
//! (feature demo "a time is required").

mod common;

use anyhow::{Result, bail};
use b42_auto::{review, switch};
use b42_board::auto::AutoWriter;
use b42_board::db::load_board;
use b42_board::model::{App, Key, View};
use b42_board::render;
use b42_board::tui::Pane;
use common::TestDb;
use sqlx::PgPool;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use tokio::runtime::{Handle, Runtime};

const WIDTH: u16 = 80;
const HEIGHT: u16 = 30;
/// The host's time zone of every test, nine hours ahead of UTC all year.
const ZONE: &str = "Asia/Tokyo";

/// What the board asked its writer to do.
#[derive(Debug, Clone, PartialEq)]
enum Call {
    On(Duration),
    Off,
    Keep(i64),
    Undo(i64),
}

type Calls = Rc<RefCell<Vec<Call>>>;

/// A fake writer: it records every call and does it with the functions of `b42 auto`.
struct FakeWriter {
    calls: Calls,
    pool: PgPool,
    runtime: Handle,
}

impl AutoWriter for FakeWriter {
    fn on(&mut self, lasting: Duration) -> Result<()> {
        self.calls.borrow_mut().push(Call::On(lasting));
        self.runtime.block_on(switch::on(&self.pool, Some(lasting)))
    }
    fn off(&mut self) -> Result<()> {
        self.calls.borrow_mut().push(Call::Off);
        self.runtime.block_on(async {
            switch::off(&self.pool).await?;
            review::list_opened(&self.pool).await
        })
    }
    fn keep(&mut self, number: i64) -> Result<()> {
        self.calls.borrow_mut().push(Call::Keep(number));
        self.runtime.block_on(review::keep(&self.pool, number))
    }
    fn undo(&mut self, number: i64) -> Result<()> {
        self.calls.borrow_mut().push(Call::Undo(number));
        self.runtime.block_on(review::undo(&self.pool, number))
    }
}

/// A writer whose every write fails.
struct Broken;

impl AutoWriter for Broken {
    fn on(&mut self, _lasting: Duration) -> Result<()> {
        bail!("disk is full")
    }
    fn off(&mut self) -> Result<()> {
        bail!("disk is full")
    }
    fn keep(&mut self, _number: i64) -> Result<()> {
        bail!("disk is full")
    }
    fn undo(&mut self, _number: i64) -> Result<()> {
        bail!("disk is full")
    }
}

/// A migrated schema with one open inbox item.
struct Board {
    runtime: Runtime,
    db: TestDb,
    calls: Calls,
}

impl Board {
    fn new() -> Board {
        // SAFETY: nextest runs each test in its own process, and no other thread runs yet.
        unsafe { std::env::set_var("TZ", ZONE) };
        let runtime = Runtime::new().unwrap();
        let db = runtime.block_on(async {
            let db = TestDb::migrated().await;
            db.exec(
                "insert into inbox_items (kind, subject, title, body, options) values \
                 ('intent', 'demo F21', 'gift wrapping', 'b', '{approve,drop}')",
            )
            .await
            .unwrap();
            db
        });
        Board {
            runtime,
            db,
            calls: Calls::default(),
        }
    }

    fn exec(&self, sql: &str) {
        self.runtime.block_on(self.db.exec(sql)).unwrap();
    }

    /// Auto mode on since 10:02 on 2 January 2026 until 12:04 in 2099, host time.
    fn on_until_2099(&self) {
        self.exec(
            "insert into auto_mode (period, on_since, ends_at) values \
             (1, '2026-01-02 01:02:30+00', '2099-01-02 03:04:30+00')",
        );
    }

    /// Auto mode whose time ran out at 12:04 on 2 January 2026, host time.
    fn ran_out(&self) {
        self.exec(
            "insert into auto_mode (period, on_since, ends_at) values \
             (1, '2026-01-02 01:02:30+00', '2026-01-02 03:04:30+00')",
        );
    }

    /// Record a decision of bureau42; gives its number.
    fn decision(&self, case: &str, asked: &str, answer: &str, critical: bool) -> i64 {
        self.runtime
            .block_on(
                sqlx::query_scalar(
                    "insert into auto_decisions (period, item_id, item_case, thing, asked, \
                     answer, why, undo, critical) \
                     values (1, 1, $1, 'a thing', $2, $3, 'why', 'undo', $4) returning number",
                )
                .bind(case)
                .bind(asked)
                .bind(answer)
                .bind(critical)
                .fetch_one(&self.db.pool),
            )
            .unwrap()
    }

    fn reviewed(&self, number: i64) -> Option<String> {
        self.runtime
            .block_on(
                sqlx::query_scalar("select review from auto_decisions where number = $1")
                    .bind(number)
                    .fetch_one(&self.db.pool),
            )
            .unwrap()
    }

    fn undo_requests(&self) -> Vec<i64> {
        self.runtime
            .block_on(
                sqlx::query_scalar("select decision from auto_undos order by decision")
                    .fetch_all(&self.db.pool),
            )
            .unwrap()
    }

    fn is_on(&self) -> bool {
        self.runtime.block_on(switch::is_on(&self.db.pool)).unwrap()
    }

    /// As `b42 auto review` remembers that it printed the list.
    fn open_list_from_cli(&self) {
        self.runtime
            .block_on(review::list_opened(&self.db.pool))
            .unwrap();
    }

    /// The panel without any writer, freshly loaded.
    fn look(&self) -> App {
        App::new(self.runtime.block_on(load_board(&self.db.pool)).unwrap())
    }

    /// The panel with the fake writer.
    fn app(&self) -> App {
        self.look().with_auto_writer(Box::new(FakeWriter {
            calls: self.calls.clone(),
            pool: self.db.pool.clone(),
            runtime: self.runtime.handle().clone(),
        }))
    }

    fn refresh(&self, app: &mut App) {
        let data = self.runtime.block_on(load_board(&self.db.pool)).unwrap();
        Pane::set_data(app, data);
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.borrow().clone()
    }

    fn drop(self) {
        self.runtime.block_on(self.db.drop());
    }
}

/// A character typed in the pane, mapped as the terminal loop maps it: text while a line is
/// open, else the pane's letters before the common keys.
fn press(app: &mut App, c: char) {
    let key = if Pane::editing(app) || Pane::letters(app).contains(c) {
        Key::Char(c)
    } else {
        match c {
            'q' => Key::Quit,
            'j' => Key::Down,
            'k' => Key::Up,
            '1'..='9' => Key::Digit(c),
            _ => return,
        }
    };
    assert!(!Pane::key(app, key), "`{c}` quit the board");
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, c);
    }
}

fn enter(app: &mut App) {
    assert!(!Pane::key(app, Key::Enter), "enter quit the board");
}

fn esc(app: &mut App) {
    assert!(!Pane::key(app, Key::Esc), "esc quit the board");
}

/// `a` while auto mode is not on asks for the time.
fn ask_time(app: &mut App) {
    press(app, 'a');
    assert!(Pane::editing(app), "`a` asked for no time");
}

fn screen(app: &App) -> String {
    render::frame_text(app, WIDTH, HEIGHT)
}

fn assert_shows(app: &App, want: &str) {
    let text = screen(app);
    assert!(text.contains(want), "missing {want:?} in:\n{text}");
}

fn assert_hides(app: &App, unwanted: &str) {
    let text = screen(app);
    assert!(
        !text.contains(unwanted),
        "{unwanted:?} is shown in:\n{text}"
    );
}

#[test]
fn while_on_the_board_says_since_when_and_until_when_in_host_time() {
    let board = Board::new();
    board.on_until_2099();
    let app = board.look();
    assert_shows(&app, "AUTO since 2026-01-02 10:02 until 2099-01-02 12:04");
    assert_hides(&app, "auto mode ended");
    // The rest of the board stays.
    assert_shows(&app, "gift wrapping");
    drop(app);
    board.drop();
}

#[test]
fn after_the_time_ran_out_the_board_says_when_and_how_many_decisions_wait() {
    let board = Board::new();
    board.ran_out();
    board.decision("intent", "Approve the vouchers?", "approve", true);
    board.decision("question", "May the chat act?", "option B7", true);
    // Neither waits: one is not critical, one is reviewed.
    board.decision("retry", "Retry the fix?", "retry", false);
    let kept = board.decision("cut", "Approve the cut?", "approve", true);
    board
        .runtime
        .block_on(review::keep(&board.db.pool, kept))
        .unwrap();

    let app = board.look();
    assert_shows(&app, "auto mode ended 2026-01-02 12:04");
    assert_shows(&app, "2 decisions wait");
    assert_hides(&app, "AUTO since");
    assert_shows(&app, "gift wrapping");
    drop(app);
    board.drop();
}

#[test]
fn after_the_time_ran_out_one_waiting_decision_is_counted_as_one() {
    let board = Board::new();
    board.ran_out();
    board.decision("intent", "Approve the vouchers?", "approve", true);
    let app = board.look();
    assert_shows(&app, "auto mode ended 2026-01-02 12:04");
    assert_shows(&app, "1 decision waits");
    drop(app);
    board.drop();
}

#[test]
fn the_ended_banner_stays_until_the_list_was_opened() {
    let board = Board::new();
    board.ran_out();
    board.decision("intent", "Approve the vouchers?", "approve", true);
    // Opened before this period began: that says nothing about this end.
    board.exec("update auto_mode set list_opened_at = '2026-01-01 00:00+00'");
    let mut app = board.look();
    assert_shows(&app, "auto mode ended 2026-01-02 12:04");

    board.open_list_from_cli();
    board.refresh(&mut app);
    assert_hides(&app, "auto mode ended");
    assert_hides(&app, "decision waits");
    drop(app);
    board.drop();
}

#[test]
fn a_time_is_required_a_asks_for_it_and_8h_switches_on_and_the_board_says_so() {
    let board = Board::new();
    let mut app = board.app();
    let before = screen(&app);
    assert_hides(&app, "AUTO since");

    ask_time(&mut app);
    assert_ne!(screen(&app), before, "the prompt line is on the board");
    type_text(&mut app, "8");
    // The 2 s refresh keeps the line and what is typed.
    board.refresh(&mut app);
    assert!(Pane::editing(&app));
    type_text(&mut app, "h");
    assert_eq!(app.view, View::Needs, "`8` was text");
    assert_shows(&app, "8h");
    assert_eq!(board.calls(), [], "nothing happens before enter");

    enter(&mut app);
    assert!(!Pane::editing(&app), "the line is closed");
    assert_eq!(board.calls(), [Call::On(Duration::from_secs(8 * 3600))]);
    assert!(board.is_on());

    board.refresh(&mut app);
    let (since, until): (String, String) = board
        .runtime
        .block_on(
            sqlx::query_as(
                "select to_char(on_since at time zone $1, 'YYYY-MM-DD HH24:MI'), \
                 to_char(ends_at at time zone $1, 'YYYY-MM-DD HH24:MI') from auto_mode",
            )
            .bind(ZONE)
            .fetch_one(&board.db.pool),
        )
        .unwrap();
    assert_shows(&app, &format!("AUTO since {since} until {until}"));
    drop(app);
    board.drop();
}

#[test]
fn a_time_is_required_enter_without_one_does_not_switch_on() {
    let board = Board::new();
    let mut app = board.app();

    for text in ["", "soon", "0h", "8"] {
        // A refused time may keep the line open; drop it before the next try.
        if Pane::editing(&app) {
            esc(&mut app);
        }
        ask_time(&mut app);
        type_text(&mut app, text);
        enter(&mut app);
        assert_eq!(board.calls(), [], "{text:?} is no time");
        assert!(!board.is_on(), "{text:?} switched auto mode on");
    }
    board.refresh(&mut app);
    assert_hides(&app, "AUTO since");
    drop(app);
    board.drop();
}

#[test]
fn esc_on_the_time_prompt_leaves_auto_mode_off() {
    let board = Board::new();
    let mut app = board.app();
    let before = screen(&app);

    ask_time(&mut app);
    type_text(&mut app, "8h");
    esc(&mut app);

    assert!(!Pane::editing(&app), "the line is closed");
    assert_eq!(board.calls(), []);
    assert_eq!(screen(&app), before);
    drop(app);
    board.drop();
}

#[test]
fn after_the_time_ran_out_a_asks_for_a_new_time() {
    let board = Board::new();
    board.ran_out();
    let mut app = board.app();

    ask_time(&mut app);
    type_text(&mut app, "30m");
    enter(&mut app);
    assert_eq!(board.calls(), [Call::On(Duration::from_secs(30 * 60))]);

    board.refresh(&mut app);
    assert_shows(&app, "AUTO since ");
    assert_hides(&app, "auto mode ended");
    drop(app);
    board.drop();
}

#[test]
fn a_while_on_switches_off_and_shows_the_critical_list() {
    let board = Board::new();
    board.on_until_2099();
    board.decision("intent", "Approve the vouchers?", "send back", true);
    board.decision("question", "May the chat act?", "option B7", true);
    board.decision("retry", "Retry the fix?", "retry", false);
    let kept = board.decision("cut", "Approve the cut?", "approve", true);
    board
        .runtime
        .block_on(review::keep(&board.db.pool, kept))
        .unwrap();
    let mut app = board.app();
    assert_hides(&app, "Approve the vouchers?");

    press(&mut app, 'a');
    assert!(!Pane::editing(&app), "switching off asks nothing");
    assert_eq!(board.calls(), [Call::Off]);
    assert!(!board.is_on());

    board.refresh(&mut app);
    assert_shows(&app, "Approve the vouchers?");
    assert_shows(&app, "send back");
    assert_shows(&app, "May the chat act?");
    assert_shows(&app, "option B7");
    assert_hides(&app, "Retry the fix?");
    assert_hides(&app, "Approve the cut?");
    assert_hides(&app, "AUTO since");
    assert_hides(&app, "auto mode ended");
    drop(app);
    board.drop();
}

#[test]
fn in_the_list_k_keeps_and_u_undoes_the_selected_decision() {
    let board = Board::new();
    board.on_until_2099();
    let first = board.decision("intent", "Approve the vouchers?", "approve", true);
    let second = board.decision("question", "May the chat act?", "option B7", true);
    let third = board.decision("cut", "Approve the cut?", "approve", true);
    let mut app = board.app();
    press(&mut app, 'a');
    board.refresh(&mut app);

    // The oldest is selected.
    press(&mut app, 'k');
    assert_eq!(board.calls(), [Call::Off, Call::Keep(first)]);
    assert_eq!(board.reviewed(first).as_deref(), Some("kept"));
    board.refresh(&mut app);
    assert_hides(&app, "Approve the vouchers?");
    assert_shows(&app, "May the chat act?");
    assert_shows(&app, "Approve the cut?");

    press(&mut app, 'j');
    press(&mut app, 'u');
    assert_eq!(
        board.calls(),
        [Call::Off, Call::Keep(first), Call::Undo(third)]
    );
    assert_eq!(board.reviewed(third).as_deref(), Some("undone"));
    assert_eq!(board.undo_requests(), [third]);
    assert_eq!(board.reviewed(second), None);
    board.refresh(&mut app);
    assert_hides(&app, "Approve the cut?");
    assert_shows(&app, "May the chat act?");
    drop(app);
    board.drop();
}

#[test]
fn in_the_list_u_does_not_undo_a_deploy_which_offers_only_keep() {
    let board = Board::new();
    board.on_until_2099();
    let deploy = board.decision("deploy", "Deploy build 7?", "approve", true);
    let mut app = board.app();
    press(&mut app, 'a');
    board.refresh(&mut app);
    assert_shows(&app, "Deploy build 7?");

    press(&mut app, 'u');
    assert_eq!(board.reviewed(deploy), None);
    assert_eq!(board.undo_requests(), Vec::<i64>::new());
    board.refresh(&mut app);
    assert_shows(&app, "Deploy build 7?");

    press(&mut app, 'k');
    assert_eq!(board.reviewed(deploy).as_deref(), Some("kept"));
    drop(app);
    board.drop();
}

#[test]
fn esc_leaves_the_list_and_the_board_is_back() {
    let board = Board::new();
    board.on_until_2099();
    let first = board.decision("intent", "Approve the vouchers?", "approve", true);
    let mut app = board.app();
    press(&mut app, 'a');
    board.refresh(&mut app);
    assert_shows(&app, "Approve the vouchers?");

    esc(&mut app);
    assert_hides(&app, "Approve the vouchers?");
    assert_shows(&app, "gift wrapping");
    // The refresh does not bring the list back.
    board.refresh(&mut app);
    assert_hides(&app, "Approve the vouchers?");
    // `k` and `u` are no review keys any more.
    press(&mut app, 'k');
    press(&mut app, 'u');
    assert_eq!(board.calls(), [Call::Off]);
    assert_eq!(board.reviewed(first), None);
    drop(app);
    board.drop();
}

#[test]
fn a_failed_switch_off_shows_on_the_board_and_auto_mode_stays_on() {
    let board = Board::new();
    board.on_until_2099();
    let mut app = board.look().with_auto_writer(Box::new(Broken));

    press(&mut app, 'a');
    assert_shows(&app, "disk is full");
    board.refresh(&mut app);
    assert_shows(&app, "AUTO since 2026-01-02 10:02 until 2099-01-02 12:04");
    drop(app);
    board.drop();
}

#[test]
fn a_failed_switch_on_shows_on_the_board() {
    let board = Board::new();
    let mut app = board.look().with_auto_writer(Box::new(Broken));

    ask_time(&mut app);
    type_text(&mut app, "8h");
    enter(&mut app);

    assert_shows(&app, "disk is full");
    assert!(!Pane::editing(&app), "the line is closed");
    drop(app);
    board.drop();
}
