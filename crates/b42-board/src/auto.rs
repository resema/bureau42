//! Auto mode on the board (F179 story `board`): the banner, the key `a` and the critical list.

use crate::model::{App, Key, Prompt};
use b42_auto::review::Decision;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// What the auto mode keys of the board write through: the same functions as `b42 auto`. An
/// error is shown on the board.
pub trait AutoWriter {
    /// Switch on for `lasting` from now.
    fn on(&mut self, lasting: Duration) -> anyhow::Result<()>;
    /// Switch off.
    fn off(&mut self) -> anyhow::Result<()>;
    /// Keep decision `number`.
    fn keep(&mut self, number: i64) -> anyhow::Result<()>;
    /// Ask to undo decision `number`.
    fn undo(&mut self, number: i64) -> anyhow::Result<()>;
}

/// What the board says of auto mode; times are `YYYY-MM-DD HH:MM` in the host's time zone.
#[derive(Debug, Clone, PartialEq)]
pub enum AutoMode {
    On {
        since: String,
        until: String,
    },
    /// The time ran out and the list was not opened since.
    Ended {
        at: String,
    },
}

/// The selection in the open critical list.
#[derive(Debug, Clone, Default)]
pub(crate) struct List {
    pub(crate) index: usize,
    /// The decision at `index`: the selection follows it through a refresh.
    number: Option<i64>,
}

#[derive(Clone)]
pub(crate) struct SharedAutoWriter(Rc<RefCell<Box<dyn AutoWriter>>>);

impl std::fmt::Debug for SharedAutoWriter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AutoWriter")
    }
}

/// A time as `b42 auto on --for` takes it: a whole number above 0 and `s`, `m`, `h` or `d`.
fn parse_time(text: &str) -> Option<Duration> {
    let unit = text.chars().last()?;
    let seconds: u64 = match unit {
        's' => 1,
        'm' => 60,
        'h' => 60 * 60,
        'd' => 24 * 60 * 60,
        _ => return None,
    };
    let number: u64 = text.strip_suffix(unit)?.parse().ok()?;
    let seconds = number.checked_mul(seconds).filter(|s| *s > 0)?;
    Some(Duration::from_secs(seconds))
}

impl App {
    /// A panel whose auto mode keys write through `writer`; without one nothing is stored.
    pub fn with_auto_writer(mut self, writer: Box<dyn AutoWriter>) -> App {
        self.auto_writer = Some(SharedAutoWriter(Rc::new(RefCell::new(writer))));
        self
    }

    /// The selected entry of the critical list; `None` while the list is not shown.
    pub fn list_selected(&self) -> Option<usize> {
        self.list.as_ref().map(|l| l.index)
    }

    /// Do one write; `true` when it went through. A failure is shown on the board.
    fn auto_write(
        &mut self,
        what: &str,
        write: impl FnOnce(&mut dyn AutoWriter) -> anyhow::Result<()>,
    ) -> bool {
        let Some(writer) = &self.auto_writer else {
            return false;
        };
        let done = write(writer.0.borrow_mut().as_mut());
        let through = done.is_ok();
        match done {
            Ok(()) => self.wrote = true,
            Err(e) => self.message = Some(format!("{what} failed: {e:#}")),
        }
        through
    }

    /// `a`: switch off and show the critical list, or ask for the time to switch on for.
    pub(crate) fn auto_key(&mut self) {
        if !matches!(self.data.auto, Some(AutoMode::On { .. })) {
            self.prompt = Some(Prompt::Auto(String::new()));
        } else if self.auto_write("switch off", |w| w.off()) {
            self.data.auto = None;
            self.list = Some(List::default());
            self.place_list();
        }
    }

    /// `enter` on the time prompt.
    pub(crate) fn switch_on(&mut self, typed: &str) {
        match parse_time(typed.trim()) {
            Some(lasting) => {
                self.auto_write("switch on", |w| w.on(lasting));
            }
            None => {
                self.message = Some("auto mode needs a time: s, m, h or d, such as 8h".into());
            }
        }
    }

    /// A key while the critical list is shown. Returns `true` when the panel should quit.
    pub(crate) fn list_key(&mut self, key: Key) -> bool {
        let Some(list) = &mut self.list else {
            return false;
        };
        let last = self.data.critical.len().saturating_sub(1);
        match key {
            Key::Quit => return true,
            Key::Esc => self.list = None,
            Key::Up | Key::Down => {
                list.index = match key {
                    Key::Up => list.index.saturating_sub(1),
                    _ => (list.index + 1).min(last),
                };
                list.number = self.data.critical.get(list.index).map(|d| d.number);
            }
            Key::Char(c @ ('k' | 'u')) => self.review(c),
            _ => {}
        }
        false
    }

    /// `k` keeps and `u` undoes the selected decision.
    fn review(&mut self, key: char) {
        let Some(number) = self.list.as_ref().and_then(|l| l.number) else {
            return;
        };
        let done = match key {
            'k' => self.auto_write("keep", |w| w.keep(number)),
            _ => self.auto_write("undo", |w| w.undo(number)),
        };
        if done {
            // Gone at once: a second key before the refresh is for the next one.
            self.data.critical.retain(|d: &Decision| d.number != number);
            self.place_list();
        }
    }

    /// Put the list's selection where it belongs after the list changed.
    pub(crate) fn place_list(&mut self) {
        let Some(list) = &mut self.list else {
            return;
        };
        let critical = &self.data.critical;
        list.index = critical
            .iter()
            .position(|d| Some(d.number) == list.number)
            .unwrap_or_else(|| list.index.min(critical.len().saturating_sub(1)));
        list.number = critical.get(list.index).map(|d| d.number);
    }
}
