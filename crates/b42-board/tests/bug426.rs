//! Bug #426: a `refresh failed` message stays after the next refresh succeeds.

use b42_board::demo;
use b42_board::inbox::{InboxPane, option_key};
use b42_board::model::{App, Key};
use b42_board::tui::{Pane, PausedInbox};

/// What the refresh loop hands a pane when a load fails.
const FAILED: &str = "refresh failed: pool timed out while waiting for an open connection";

#[test]
fn bug426_board_drops_refresh_failed_after_a_good_refresh() {
    let mut app = App::new(demo::board());

    // The result of a key is not the refresh's to take away.
    app.key(Key::Enter);
    let answer = app.message.clone();
    assert!(answer.is_some());
    Pane::set_data(&mut app, demo::board());
    assert_eq!(app.message, answer);

    Pane::set_error(&mut app, Some(FAILED.into()));
    assert_eq!(app.message.as_deref(), Some(FAILED));
    Pane::set_data(&mut app, demo::board());
    assert_eq!(app.message, None);
}

#[test]
fn bug426_inbox_drops_refresh_failed_after_a_good_refresh() {
    let inbox = InboxPane::new(demo::inbox(), Box::new(|_, _, _| Ok(())));
    let mut pane = PausedInbox(inbox);

    // A key no option has: its message outlives a good refresh.
    let unused = 'z';
    let options = &pane.0.current().unwrap().options;
    assert!(
        options
            .iter()
            .enumerate()
            .all(|(i, o)| option_key(o, i) != unused)
    );
    pane.key(Key::Char(unused));
    let answer = pane.0.message.clone();
    assert!(answer.is_some());
    pane.set_data((demo::inbox(), None));
    assert_eq!(pane.0.message, answer);

    pane.set_error(Some(FAILED.into()));
    assert_eq!(pane.0.message.as_deref(), Some(FAILED));
    pane.set_data((demo::inbox(), None));
    assert_eq!(pane.0.message, None);
}
