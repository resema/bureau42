//! `p` on the board pauses and resumes (#234, story `board-key`; feature demo
//! "from the board").

mod common;

use anyhow::{Result, bail};
use b42_board::db::{load_board, pause_from_board, resume_from_board};
use b42_board::demo;
use b42_board::model::{App, Key, View, Writer};
use b42_board::render;
use b42_board::tui::Pane;
use b42_store::pause;
use common::TestDb;
use sqlx::PgPool;
use tokio::runtime::{Handle, Runtime};

const WIDTH: u16 = 80;
const HEIGHT: u16 = 24;
/// Holds `q`, `j`, `k` and a digit.
const NOTE: &str = "quick job, back at 3";

/// A row of `pauses`, without its times.
#[derive(Debug, PartialEq, sqlx::FromRow)]
struct Stored {
    paused_by: String,
    paused_via: String,
    note: Option<String>,
    resumed_by: Option<String>,
    resumed_via: Option<String>,
}

fn open_pause(via: &str, who: &str, note: Option<&str>) -> Stored {
    Stored {
        paused_by: who.into(),
        paused_via: via.into(),
        note: note.map(Into::into),
        resumed_by: None,
        resumed_via: None,
    }
}

/// The writer as main.rs gives it to the pane, for the user `alice`.
struct BoardWriter {
    pool: PgPool,
    runtime: Handle,
}

impl Writer for BoardWriter {
    fn pause(&mut self, note: Option<&str>) -> Result<()> {
        self.runtime
            .block_on(pause_from_board(&self.pool, "alice", note))
    }
    fn resume(&mut self) -> Result<()> {
        self.runtime
            .block_on(resume_from_board(&self.pool, "alice"))
    }
}

/// A writer whose every write fails.
struct Broken;

impl Writer for Broken {
    fn pause(&mut self, _note: Option<&str>) -> Result<()> {
        bail!("disk is full")
    }
    fn resume(&mut self) -> Result<()> {
        bail!("disk is full")
    }
}

/// A migrated schema with two open inbox items, so that `j` could move.
struct Board {
    runtime: Runtime,
    db: TestDb,
}

impl Board {
    fn new() -> Board {
        let runtime = Runtime::new().unwrap();
        let db = runtime.block_on(async {
            let db = TestDb::migrated().await;
            db.exec(
                "insert into inbox_items (kind, subject, title, body, options) values \
                 ('intent', 'demo F21', 'gift wrapping', 'b', '{approve,drop}'), \
                 ('intent', 'demo F22', 'vouchers', 'b', '{approve,drop}')",
            )
            .await
            .unwrap();
            db
        });
        Board { runtime, db }
    }

    /// The panel as `b42 board` builds it.
    fn app(&self) -> App {
        let data = self.runtime.block_on(load_board(&self.db.pool)).unwrap();
        App::new(data).with_writer(Box::new(BoardWriter {
            pool: self.db.pool.clone(),
            runtime: self.runtime.handle().clone(),
        }))
    }

    fn refresh(&self, app: &mut App) {
        let data = self.runtime.block_on(load_board(&self.db.pool)).unwrap();
        Pane::set_data(app, data);
    }

    /// As `b42 pause` does.
    fn pause_from_cli(&self, note: &str) {
        self.runtime
            .block_on(pause::pause(&self.db.pool, "bob", "cli", Some(note)))
            .unwrap();
    }

    fn pauses(&self) -> Vec<Stored> {
        self.runtime
            .block_on(
                sqlx::query_as(
                    "select paused_by, paused_via, note, resumed_by, resumed_via \
                     from pauses order by id",
                )
                .fetch_all(&self.db.pool),
            )
            .unwrap()
    }

    fn drop(self) {
        self.runtime.block_on(self.db.drop());
    }
}

/// A character typed in the pane, mapped as the terminal loop maps it: text
/// while a line is open, else the pane's letters before the common keys.
/// `true` when the pane quits.
fn press(app: &mut App, c: char) -> bool {
    let key = if Pane::editing(app) || Pane::letters(app).contains(c) {
        Key::Char(c)
    } else {
        match c {
            'q' => Key::Quit,
            'j' => Key::Down,
            'k' => Key::Up,
            '1'..='9' => Key::Digit(c),
            _ => return false,
        }
    };
    Pane::key(app, key)
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        assert!(!press(app, c), "`{c}` quit while the line was open");
    }
}

fn enter(app: &mut App) {
    assert!(!Pane::key(app, Key::Enter), "enter quit the board");
}

fn esc(app: &mut App) {
    assert!(!Pane::key(app, Key::Esc), "esc quit the board");
}

/// `p` opens the line.
fn open_line(app: &mut App) {
    assert!(!press(app, 'p'));
    assert!(Pane::editing(app), "`p` opened no prompt line");
}

fn screen(app: &App) -> String {
    render::frame_text(app, WIDTH, HEIGHT)
}

#[test]
fn from_the_board_p_note_and_enter_pause_and_the_board_says_so() {
    let board = Board::new();
    let mut app = board.app();
    let before = screen(&app);

    open_line(&mut app);
    assert_ne!(screen(&app), before, "the prompt line is on the board");
    type_text(&mut app, &NOTE[..9]);
    // The 2 s refresh keeps the line and what is typed.
    board.refresh(&mut app);
    assert!(Pane::editing(&app));
    type_text(&mut app, &NOTE[9..]);
    assert!(screen(&app).contains(NOTE), "{}", screen(&app));
    assert_eq!(board.pauses(), [], "nothing is stored before enter");

    enter(&mut app);
    assert!(!Pane::editing(&app), "the line is closed");
    assert_eq!(board.pauses(), [open_pause("board", "alice", Some(NOTE))]);

    board.refresh(&mut app);
    let paused = board
        .runtime
        .block_on(pause::current(&board.db.pool))
        .unwrap()
        .expect("paused");
    let line = format!("bureau42 is paused since {}: {NOTE}", paused.since);
    let after = screen(&app);
    assert!(after.lines().any(|l| l.trim() == line), "{after}");
    drop(app);
    board.drop();
}

#[test]
fn from_the_board_enter_without_a_note_pauses_with_no_note() {
    let board = Board::new();
    let mut app = board.app();

    open_line(&mut app);
    enter(&mut app);
    assert_eq!(board.pauses(), [open_pause("board", "alice", None)]);

    board.refresh(&mut app);
    let after = screen(&app);
    assert!(after.contains("bureau42 is paused since "), "{after}");
    assert!(after.contains(": no note"), "{after}");
    drop(app);
    board.drop();
}

#[test]
fn p_while_paused_asks_to_confirm_and_enter_resumes() {
    let board = Board::new();
    board.pause_from_cli("lunch");
    let mut app = board.app();
    let before = screen(&app);

    open_line(&mut app);
    assert_ne!(screen(&app), before, "the confirmation is on the board");
    assert_eq!(
        board.pauses(),
        [open_pause("cli", "bob", Some("lunch"))],
        "nothing changes before enter"
    );

    enter(&mut app);
    assert!(!Pane::editing(&app), "the line is closed");
    assert_eq!(
        board.pauses(),
        [Stored {
            resumed_by: Some("alice".into()),
            resumed_via: Some("board".into()),
            ..open_pause("cli", "bob", Some("lunch"))
        }]
    );
    board.refresh(&mut app);
    let after = screen(&app);
    assert!(!after.contains("bureau42 is paused"), "{after}");
    drop(app);
    board.drop();
}

#[test]
fn esc_on_the_pause_line_leaves_everything_as_it_is() {
    let board = Board::new();
    let mut app = board.app();
    let before = screen(&app);

    open_line(&mut app);
    type_text(&mut app, NOTE);
    esc(&mut app);

    assert!(!Pane::editing(&app), "the line is closed");
    assert_eq!(board.pauses(), []);
    assert_eq!(screen(&app), before);
    // The keys are keys again, and the dropped note does not come back.
    open_line(&mut app);
    assert!(!screen(&app).contains(NOTE), "{}", screen(&app));
    esc(&mut app);
    assert!(press(&mut app, 'q'), "`q` quits once the line is closed");
    drop(app);
    board.drop();
}

#[test]
fn esc_on_the_resume_confirmation_leaves_bureau42_paused() {
    let board = Board::new();
    board.pause_from_cli("lunch");
    let mut app = board.app();
    let before = screen(&app);

    open_line(&mut app);
    esc(&mut app);

    assert!(!Pane::editing(&app), "the line is closed");
    assert_eq!(board.pauses(), [open_pause("cli", "bob", Some("lunch"))]);
    assert_eq!(screen(&app), before);
    drop(app);
    board.drop();
}

#[test]
fn while_the_line_is_open_letters_and_digits_are_text() {
    let board = Board::new();
    let mut app = board.app();

    open_line(&mut app);
    type_text(&mut app, "jj23kqp");
    assert!(Pane::editing(&app));
    assert_eq!((app.view, app.selected), (View::Needs, 0));
    assert!(screen(&app).contains("jj23kqp"), "{}", screen(&app));
    enter(&mut app);
    assert_eq!(
        board.pauses(),
        [open_pause("board", "alice", Some("jj23kqp"))]
    );

    // The confirmation to resume takes them too: they neither act nor confirm.
    board.refresh(&mut app);
    open_line(&mut app);
    type_text(&mut app, "jj23kqp");
    assert!(Pane::editing(&app));
    assert_eq!((app.view, app.selected), (View::Needs, 0));
    assert_eq!(
        board.pauses(),
        [open_pause("board", "alice", Some("jj23kqp"))]
    );
    drop(app);
    board.drop();
}

#[test]
fn a_failed_pause_shows_on_the_board() {
    let mut app = App::new(demo::board()).with_writer(Box::new(Broken));

    open_line(&mut app);
    type_text(&mut app, "lunch");
    enter(&mut app);

    let after = screen(&app);
    assert!(after.contains("disk is full"), "{after}");
    assert!(!Pane::editing(&app), "the line is closed");
}

#[test]
fn a_failed_resume_shows_on_the_board() {
    let board = Board::new();
    board.pause_from_cli("lunch");
    let data = board.runtime.block_on(load_board(&board.db.pool)).unwrap();
    let mut app = App::new(data).with_writer(Box::new(Broken));

    open_line(&mut app);
    enter(&mut app);

    let after = screen(&app);
    assert!(after.contains("disk is full"), "{after}");
    assert!(!Pane::editing(&app), "the line is closed");
    drop(app);
    board.drop();
}

#[test]
fn without_a_writer_the_demo_board_takes_the_keys_and_stores_nothing() {
    let board = Board::new();
    // Data from a database, but no writer, as with `--demo`.
    let data = board.runtime.block_on(load_board(&board.db.pool)).unwrap();
    let mut app = App::new(data);

    open_line(&mut app);
    type_text(&mut app, NOTE);
    enter(&mut app);

    assert!(!Pane::editing(&app), "the line is closed");
    assert_eq!(board.pauses(), []);
    drop(app);
    board.drop();
}
