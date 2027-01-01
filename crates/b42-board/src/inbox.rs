//! The inbox pane's state and keys (SYS-28, U6). No I/O: answering goes
//! through a function the caller hands in, which is `b42_inbox::store::answer`
//! in the binary, the same code path as `b42 inbox answer`.

use crate::link::{Back, Link, Shared};
use crate::model::{Key, PauseLine};
use crate::tui::Pane;
use b42_inbox::AnswerError;
use b42_inbox::store::SEND_BACK;
use ratatui::{buffer::Buffer, layout::Rect, widgets::Widget};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// One open inbox item, as the pane shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct InboxItem {
    pub id: i64,
    /// What it is about, e.g. `demo F21`.
    pub reference: String,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub options: Vec<String>,
    pub age_secs: u64,
}

/// Answers an item: id, option, note. The shape of `store::answer`.
pub type Answerer = Box<dyn FnMut(i64, &str, Option<&str>) -> Result<(), AnswerError>>;

/// The key that picks `option` (the `index`th of the item): the mnemonic of
/// the usual options, else its position `1`..`9`.
pub fn option_key(option: &str, index: usize) -> char {
    match option {
        "approve" => 'a',
        SEND_BACK => 's',
        "drop" => 'd',
        "retry" => 'r',
        "yes" => 'y',
        "allow" => 'a',
        "deny" => 'd',
        "no" => 'o',
        _ => char::from_digit((index + 1).min(9) as u32, 10).unwrap_or('9'),
    }
}

pub struct InboxPane {
    pub items: Vec<InboxItem>,
    /// Index into `items`; follows `selected_id` across refreshes.
    pub selected: usize,
    pub selected_id: Option<i64>,
    /// The confirmed note, sent with the next answer.
    pub note: String,
    /// `Some` while the note line is being edited.
    pub draft: Option<String>,
    /// Shown in the footer until the next key.
    pub message: Option<String>,
    /// The open pause, shown above the items (SYS-175).
    pub paused: Option<PauseLine>,
    /// First line of the selected item's body in view; K/J (and PgUp/PgDn) move it.
    pub scroll: usize,
    /// Set by the last draw: the rows the body has, and how far it can scroll.
    pub body_rows: Cell<usize>,
    pub max_scroll: Cell<usize>,
    answer: Answerer,
    /// The selection shared with the panel; `None` when the pane works alone.
    shared: Option<Shared>,
    /// The last hand-over from the panel that this pane has seen.
    entered: Option<String>,
    /// The item in view changed by something other than a move here.
    replaced: bool,
}

impl InboxPane {
    pub fn new(items: Vec<InboxItem>, answer: Answerer) -> InboxPane {
        let mut pane = InboxPane {
            items: Vec::new(),
            selected: 0,
            selected_id: None,
            note: String::new(),
            draft: None,
            message: None,
            paused: None,
            scroll: 0,
            body_rows: Cell::new(0),
            max_scroll: Cell::new(0),
            answer,
            shared: None,
            entered: None,
            replaced: false,
        };
        pane.apply(items);
        pane
    }

    /// Share the selection with the panel.
    pub fn with_link(mut self, link: Rc<RefCell<dyn Link>>) -> InboxPane {
        let mut shared = Shared::new(link);
        self.entered = shared.entered();
        shared.pull();
        self.shared = Some(shared);
        if !self.follow()
            && let Some(id) = self.selected_id
        {
            self.publish(id);
        }
        self
    }

    fn publish(&mut self, id: i64) {
        if let Some(s) = self.shared.as_mut() {
            s.publish(id);
        }
    }

    /// Show the panel's pick, if this list has it.
    fn follow(&mut self) -> bool {
        let Some(shared) = self.shared.as_mut() else {
            return false;
        };
        let Some(index) = shared
            .want
            .and_then(|id| self.items.iter().position(|i| i.id == id))
        else {
            return false;
        };
        shared.want = None;
        let id = Some(self.items[index].id);
        self.selected = index;
        if id != self.selected_id {
            self.selected_id = id;
            self.note.clear();
            self.draft = None;
            self.scroll = 0;
            self.replaced = true;
        }
        true
    }

    pub fn current(&self) -> Option<&InboxItem> {
        self.items.get(self.selected)
    }

    /// Take a new item list. The selection stays on the same item id; when
    /// that item is gone, it stays at its place (clamped) and the note goes.
    /// A note line being typed stays open, empty: the next letters must not
    /// answer the item that took its place.
    fn apply(&mut self, items: Vec<InboxItem>) {
        let kept = self
            .selected_id
            .and_then(|id| items.iter().position(|i| i.id == id));
        self.items = items;
        if let Some(s) = self.shared.as_mut() {
            s.pull();
        }
        if self.follow() {
            return;
        }
        self.selected =
            kept.unwrap_or_else(|| self.selected.min(self.items.len().saturating_sub(1)));
        let id = self.current().map(|i| i.id);
        if id != self.selected_id {
            self.note.clear();
            self.draft = self.draft.take().and(id).map(|_| String::new());
            self.scroll = 0;
            self.replaced = true;
            self.selected_id = id;
            if let Some(id) = id {
                self.publish(id);
            }
        }
    }

    fn move_to(&mut self, index: usize) {
        let index = index.min(self.items.len().saturating_sub(1));
        if index != self.selected {
            self.selected = index;
            self.selected_id = self.current().map(|i| i.id);
            self.note.clear();
            self.scroll = 0;
        }
        if let Some(id) = self.selected_id {
            self.publish(id);
        }
    }

    fn edit_key(&mut self, key: Key) {
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        if matches!(key, Key::Enter | Key::Esc) {
            self.message = None;
        }
        match key {
            Key::Enter => self.note = self.draft.take().unwrap_or_default(),
            Key::Esc => self.draft = None,
            Key::Backspace => {
                draft.pop();
            }
            Key::Char(c) | Key::Digit(c) => draft.push(c),
            _ => {}
        }
    }

    fn choose(&mut self, index: usize) {
        let Some(item) = self.current() else { return };
        let Some(option) = item.options.get(index).cloned() else {
            return;
        };
        let id = item.id;
        let note = (!self.note.trim().is_empty()).then(|| self.note.clone());
        self.message = Some(match (self.answer)(id, &option, note.as_deref()) {
            Ok(()) => {
                self.note.clear();
                // Gone from the list now; the next refresh confirms it.
                let mut rest = self.items.clone();
                rest.retain(|i| i.id != id);
                self.apply(rest);
                format!("answered #{id}: {option}")
            }
            Err(AnswerError::NoteRequired) => {
                self.draft = Some(String::new());
                format!("'{option}' needs a note: type, enter, {option} again")
            }
            Err(AnswerError::AlreadyAnswered) => format!("#{id} was already answered"),
            Err(AnswerError::UnknownId) => format!("no item #{id}"),
            Err(AnswerError::InvalidOption) => format!("'{option}' is not an option of #{id}"),
            Err(AnswerError::Db(e)) => format!("#{id}: {e}"),
        });
    }

    fn answer_key(&mut self, key: Key) {
        let Some(item) = self.current() else { return };
        let (c, index) = match key {
            Key::Char(c) => (
                c,
                item.options
                    .iter()
                    .enumerate()
                    .position(|(i, o)| option_key(o, i) == c),
            ),
            Key::Digit(c) => (c, c.to_digit(10).map(|d| d as usize - 1)),
            _ => return,
        };
        match index {
            Some(i) if i < item.options.len() => self.choose(i),
            _ => self.message = Some(format!("#{} has no option on '{c}'", item.id)),
        }
    }
}

impl InboxPane {
    /// Take the open pause from a refresh; it is no item.
    pub fn set_pause(&mut self, pause: Option<b42_store::pause::Pause>) {
        self.paused = pause.map(Into::into);
    }
}

impl Pane for InboxPane {
    type Data = Vec<InboxItem>;

    fn draw(&self, area: Rect, buf: &mut Buffer) {
        crate::inbox_render::Screen(self).render(area, buf);
    }

    fn set_data(&mut self, data: Vec<InboxItem>) {
        // A good refresh ends a failed one; other messages wait for a key.
        self.message
            .take_if(|m| m.starts_with(crate::tui::REFRESH_FAILED));
        self.apply(data);
    }

    fn sync(&mut self) -> bool {
        let Some(shared) = self.shared.as_mut() else {
            return false;
        };
        let news = shared.pull();
        let entered = shared.entered();
        if entered != self.entered {
            // The panel handed the keyboard over: the pane has the keys, not
            // its note line.
            self.entered = entered;
            if let Some(draft) = self.draft.take() {
                self.note = draft;
            }
        }
        // A pick this list lacks may be newer than the list: reload once.
        !self.follow() && news
    }

    fn take_replaced(&mut self) -> bool {
        std::mem::take(&mut self.replaced)
    }

    fn key(&mut self, key: Key) -> bool {
        if self.draft.is_some() {
            self.edit_key(key);
            return false;
        }
        self.message = None;
        match key {
            Key::Quit => return true,
            Key::Esc => match self.shared.as_ref().map_or(Back::Alone, Shared::back) {
                Back::Alone => return true,
                Back::Moved => {}
                Back::Stuck => {
                    self.message = Some("cannot move to the panel; q quits".into());
                }
            },
            Key::Down => self.move_to(self.selected + 1),
            Key::Up => self.move_to(self.selected.saturating_sub(1)),
            Key::PageDown => {
                let page = self.body_rows.get().saturating_sub(1).max(1);
                self.scroll = (self.scroll + page).min(self.max_scroll.get());
            }
            Key::PageUp => {
                let page = self.body_rows.get().saturating_sub(1).max(1);
                self.scroll = self.scroll.saturating_sub(page);
            }
            Key::Char('n') => {
                if self.current().is_some() {
                    self.draft = Some(self.note.clone());
                }
            }
            Key::Char(_) | Key::Digit(_) => self.answer_key(key),
            Key::Tab | Key::Enter | Key::Backspace => {}
        }
        false
    }

    fn letters(&self) -> &'static str {
        "asdryon"
    }

    fn editing(&self) -> bool {
        self.draft.is_some()
    }

    fn set_error(&mut self, error: Option<String>) {
        if let Some(e) = error {
            self.message = Some(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use std::cell::RefCell;
    use std::rc::Rc;

    type Calls = Rc<RefCell<Vec<(i64, String, Option<String>)>>>;

    fn pane(items: Vec<InboxItem>) -> (InboxPane, Calls) {
        let calls: Calls = Rc::default();
        let log = calls.clone();
        let answer: Answerer = Box::new(move |id, option, note| {
            log.borrow_mut()
                .push((id, option.into(), note.map(Into::into)));
            if option == SEND_BACK && note.is_none() {
                Err(AnswerError::NoteRequired)
            } else {
                Ok(())
            }
        });
        (InboxPane::new(items, answer), calls)
    }

    fn type_note(p: &mut InboxPane, text: &str) {
        p.key(Key::Char('n'));
        for c in text.chars() {
            p.key(Key::Char(c));
        }
        p.key(Key::Enter);
    }

    #[test]
    fn option_keys_follow_the_options_of_the_item() {
        assert_eq!(option_key("approve", 0), 'a');
        assert_eq!(option_key("send back", 1), 's');
        assert_eq!(option_key("retry", 0), 'r');
        assert_eq!(option_key("no", 1), 'o');
        assert_eq!(option_key("B", 0), '1');
    }

    #[test]
    fn a_key_answers_with_the_item_own_option() {
        let (mut p, calls) = pane(demo::inbox());
        p.key(Key::Char('a'));
        assert_eq!(*calls.borrow(), vec![(21, "approve".into(), None)]);
        assert_eq!(p.message.as_deref(), Some("answered #21: approve"));
        // The answered item is gone; the next one is selected.
        assert_eq!(p.current().unwrap().id, 16);
    }

    #[test]
    fn a_key_the_item_lacks_does_nothing_but_say_so() {
        let (mut p, calls) = pane(demo::inbox());
        p.key(Key::Down); // the exception: retry, drop
        let before = p.items.clone();
        p.key(Key::Char('a'));
        assert!(calls.borrow().is_empty());
        assert_eq!(p.items, before);
        assert_eq!(p.message.as_deref(), Some("#16 has no option on 'a'"));
        p.key(Key::Char('r'));
        assert_eq!(calls.borrow()[0].1, "retry");
    }

    #[test]
    fn send_back_without_a_note_is_refused_and_keeps_the_item() {
        let (mut p, _) = pane(demo::inbox());
        p.key(Key::Char('s'));
        assert_eq!(p.items.len(), 3);
        assert!(p.message.as_deref().unwrap().contains("needs a note"));
    }

    #[test]
    fn the_note_is_edited_confirmed_and_sent_with_the_answer() {
        let (mut p, calls) = pane(demo::inbox());
        type_note(&mut p, "round per line");
        assert_eq!(p.note, "round per line");
        p.key(Key::Char('s'));
        assert_eq!(
            *calls.borrow(),
            vec![(21, "send back".into(), Some("round per line".into()))]
        );
        assert_eq!(p.note, "");
    }

    #[test]
    fn typing_a_command_letter_into_the_note_does_not_answer() {
        let (mut p, calls) = pane(demo::inbox());
        type_note(&mut p, "a q d");
        assert!(calls.borrow().is_empty());
        assert_eq!(p.note, "a q d");
    }

    #[test]
    fn escape_cancels_the_edit_and_backspace_deletes() {
        let (mut p, _) = pane(demo::inbox());
        p.key(Key::Char('n'));
        p.key(Key::Char('x'));
        p.key(Key::Char('y'));
        p.key(Key::Backspace);
        assert_eq!(p.draft.as_deref(), Some("x"));
        assert!(!p.key(Key::Esc));
        assert!(p.draft.is_none() && p.note.is_empty());
        assert!(p.key(Key::Esc), "esc outside the note quits");
    }

    #[test]
    fn digits_pick_options_by_position() {
        let (mut p, calls) = pane(demo::inbox());
        p.key(Key::Down);
        p.key(Key::Down); // the decision item
        p.key(Key::Digit('2'));
        assert_eq!(calls.borrow()[0], (29, "A".into(), None));
    }

    #[test]
    fn q_quits_and_the_pane_never_quits_on_its_own() {
        let (mut p, _) = pane(vec![]);
        assert!(!p.key(Key::Char('a')));
        assert!(!p.key(Key::Char('n')) && p.draft.is_none());
        p.set_data(demo::inbox());
        assert!(p.key(Key::Quit));
    }

    #[test]
    fn selection_stays_on_the_item_when_another_disappears() {
        let (mut p, _) = pane(demo::inbox());
        p.key(Key::Down);
        p.key(Key::Down);
        assert_eq!(p.current().unwrap().id, 29);
        let mut rest = demo::inbox();
        rest.remove(0); // 21 is answered elsewhere
        p.set_data(rest);
        assert_eq!(p.current().unwrap().id, 29);
        assert_eq!(p.selected, 1);
    }

    #[test]
    fn a_vanished_selection_moves_to_its_neighbour_and_drops_the_note() {
        let (mut p, _) = pane(demo::inbox());
        p.key(Key::Down);
        type_note(&mut p, "x");
        let mut rest = demo::inbox();
        rest.remove(1); // 16 is gone
        p.set_data(rest);
        assert_eq!(p.current().unwrap().id, 29);
        assert_eq!(p.note, "");
    }

    #[test]
    fn the_note_survives_a_refresh_that_keeps_the_item() {
        let (mut p, _) = pane(demo::inbox());
        type_note(&mut p, "keep");
        p.set_data(demo::inbox());
        assert_eq!(p.note, "keep");
    }

    #[test]
    fn answers_the_store_refuses_show_a_short_message() {
        let answer: Answerer = Box::new(|_, _, _| Err(AnswerError::AlreadyAnswered));
        let mut p = InboxPane::new(demo::inbox(), answer);
        p.key(Key::Char('d'));
        assert_eq!(p.message.as_deref(), Some("#21 was already answered"));
        assert_eq!(p.items.len(), 3);
    }
}
