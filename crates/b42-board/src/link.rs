//! What the bureau42 panel and the inbox pane below it share (#158): the
//! selected inbox item, and the moves of the keyboard between the two. They
//! are two processes of one tab of bureau42's own herdr, so the state is a few
//! small files under `$B42_HOME/panes/<tab>`.

use b42_herdr::Herdr;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A pane whose last sign of life is older than this does not run.
const ALIVE: Duration = Duration::from_secs(5);
/// How long herdr has to move the focus.
const FOCUS_BUDGET: Duration = Duration::from_secs(2);

/// The result of going back from the inbox pane to the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Back {
    /// No panel runs beside this pane.
    Alone,
    Moved,
    /// The panel runs, but herdr did not move the focus.
    Stuck,
}

/// One pane's end of what the two share.
pub trait Link {
    /// Say that this pane runs.
    fn alive(&mut self);
    /// The item either pane selected last.
    fn item(&self) -> Option<i64>;
    fn set_item(&mut self, id: i64);
    /// Changes each time the panel hands the keyboard to the inbox pane.
    fn entered(&self) -> Option<String>;
    /// Panel: hand the keyboard to the inbox pane; `false` when it cannot.
    fn enter(&mut self) -> bool;
    /// Inbox pane: hand the keyboard back to the panel.
    fn back(&mut self) -> Back;
}

/// A pane's link and what it has read from it.
#[derive(Clone)]
pub struct Shared {
    link: Rc<RefCell<dyn Link>>,
    /// The shared item as last read or written here.
    seen: Option<i64>,
    /// The other pane's pick that this pane has not shown yet.
    pub(crate) want: Option<i64>,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared")
            .field("seen", &self.seen)
            .field("want", &self.want)
            .finish_non_exhaustive()
    }
}

impl Shared {
    pub(crate) fn new(link: Rc<RefCell<dyn Link>>) -> Shared {
        link.borrow_mut().alive();
        Shared {
            link,
            seen: None,
            want: None,
        }
    }

    /// Read the shared item; `true` when the other pane picked a new one.
    pub(crate) fn pull(&mut self) -> bool {
        let mut link = self.link.borrow_mut();
        link.alive();
        let item = link.item();
        if item.is_none() || item == self.seen {
            return false;
        }
        self.seen = item;
        self.want = item;
        true
    }

    /// This pane's pick, for the other one.
    pub(crate) fn publish(&mut self, id: i64) {
        self.link.borrow_mut().set_item(id);
        self.seen = Some(id);
        self.want = None;
    }

    pub(crate) fn entered(&self) -> Option<String> {
        self.link.borrow().entered()
    }

    pub(crate) fn enter(&self) -> bool {
        self.link.borrow_mut().enter()
    }

    pub(crate) fn back(&self) -> Back {
        self.link.borrow_mut().back()
    }
}

/// Which of the two panes this process is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Panel,
    Inbox,
}

impl Role {
    fn file(self) -> &'static str {
        match self {
            Role::Panel => "panel",
            Role::Inbox => "inbox",
        }
    }
}

/// The link through files and `herdr pane focus`.
pub struct HerdrLink {
    herdr: Herdr,
    dir: PathBuf,
    pane: String,
    role: Role,
}

impl HerdrLink {
    /// The link of pane `pane` in tab `tab`; the files are under `root`.
    pub fn new(herdr: Herdr, root: &Path, tab: &str, pane: &str, role: Role) -> HerdrLink {
        let tab: String = tab
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        HerdrLink {
            herdr,
            dir: root.join(tab),
            pane: pane.into(),
            role,
        }
    }

    /// The link of this process, when it is a pane of bureau42's own herdr.
    /// `None` anywhere else, the owner's herdr included, and in a plugin pane:
    /// the `prefix+i` overlay is not the pane below the panel. ASSUMPTION:
    /// herdr sets `HERDR_PLUGIN_ID` in plugin panes.
    pub fn from_env(role: Role) -> Option<HerdrLink> {
        if std::env::var_os("HERDR_PLUGIN_ID").is_some() {
            return None;
        }
        let pane = std::env::var("HERDR_PANE_ID").ok()?;
        let tab = std::env::var("HERDR_TAB_ID").ok()?;
        let socket = std::env::var_os("HERDR_SOCKET_PATH")?;
        let home = b42_herdr::home_dir();
        let mut herdr = Herdr::at(&home).ok()?;
        if Path::new(&socket) != herdr.socket() {
            return None;
        }
        if let Some(bin) = std::env::var_os("HERDR_BIN_PATH") {
            herdr = herdr.with_bin(bin);
        }
        Some(HerdrLink::new(
            herdr,
            &home.join("panes"),
            &tab,
            &pane,
            role,
        ))
    }

    fn read(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(name)).ok()
    }

    /// Replace a file in one step, so the other pane never reads half of it.
    /// A failure leaves the panes uncoupled, which they can work with.
    fn write(&self, name: &str, text: &str) {
        let tmp = self.dir.join(format!("{name}.{}", self.role.file()));
        let _ = std::fs::create_dir_all(&self.dir)
            .and_then(|()| std::fs::write(&tmp, text))
            .and_then(|()| std::fs::rename(&tmp, self.dir.join(name)));
    }

    fn runs(&self, role: Role) -> bool {
        std::fs::metadata(self.dir.join(role.file()))
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().map_or(true, |age| age < ALIVE))
    }

    /// ASSUMPTION: the inbox pane is the neighbour below the panel, as `b42
    /// up` lays them out, and herdr 0.9.5 has `pane focus --direction`.
    fn focus(&self, direction: &str) -> bool {
        let args = [
            "pane",
            "focus",
            "--direction",
            direction,
            "--pane",
            &self.pane,
        ];
        self.herdr.run_within(&args, FOCUS_BUDGET).is_ok()
    }
}

impl Link for HerdrLink {
    fn alive(&mut self) {
        let path = self.dir.join(self.role.file());
        let fresh = std::fs::metadata(path)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age < Duration::from_secs(1)));
        if !fresh {
            self.write(self.role.file(), &self.pane);
        }
    }

    fn item(&self) -> Option<i64> {
        self.read("item")?.trim().parse().ok()
    }

    fn set_item(&mut self, id: i64) {
        self.write("item", &id.to_string());
    }

    fn entered(&self) -> Option<String> {
        self.read("entered")
    }

    fn enter(&mut self) -> bool {
        if !self.runs(Role::Inbox) {
            return false;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        self.write("entered", &now.as_nanos().to_string());
        self.focus("down")
    }

    fn back(&mut self) -> Back {
        if !self.runs(Role::Panel) {
            Back::Alone
        } else if self.focus("up") {
            Back::Moved
        } else {
            Back::Stuck
        }
    }
}

impl Drop for HerdrLink {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.dir.join(self.role.file()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use crate::inbox::{Answerer, InboxPane};
    use crate::model::{App, Key};
    use crate::tui::Pane;
    use std::os::unix::fs::PermissionsExt;

    type Answers = Rc<RefCell<Vec<(i64, String)>>>;

    struct Tab {
        root: PathBuf,
        panel: App,
        inbox: InboxPane,
        answers: Answers,
    }

    impl Tab {
        /// Both panes on the demo data, with a fake herdr that logs its calls
        /// and exits with `status`.
        fn new(name: &str, status: i32) -> Tab {
            let root = std::env::temp_dir().join(format!("b42-link-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let bin = root.join("herdr-fake");
            let log = root.join("calls");
            std::fs::write(
                &bin,
                format!(
                    "#!/bin/sh\necho \"$*\" >> '{}'\nexit {status}\n",
                    log.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
            let link = |pane: &str, role| {
                let herdr = Herdr::at(&root).unwrap().with_bin(&bin);
                Rc::new(RefCell::new(HerdrLink::new(
                    herdr, &root, "w1:t1", pane, role,
                )))
            };
            let answers: Answers = Rc::default();
            let to = answers.clone();
            let answer: Answerer = Box::new(move |id, option, _| {
                to.borrow_mut().push((id, option.into()));
                Ok(())
            });
            Tab {
                panel: App::new(demo::board()).with_link(link("w1:p1", Role::Panel)),
                inbox: InboxPane::new(demo::inbox(), answer).with_link(link("w1:p2", Role::Inbox)),
                answers,
                root,
            }
        }

        fn calls(&self) -> String {
            std::fs::read_to_string(self.root.join("calls")).unwrap_or_default()
        }

        fn panel(&mut self, key: Key) {
            self.panel.key(key);
            self.inbox.sync();
        }

        fn inbox(&mut self, key: Key) -> bool {
            let quit = self.inbox.key(key);
            Pane::sync(&mut self.panel);
            quit
        }

        fn shown(&self) -> (i64, i64) {
            (
                self.panel.data.needs_you[self.panel.selected].id,
                self.inbox.current().unwrap().id,
            )
        }
    }

    impl Drop for Tab {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn enter_moves_to_the_inbox_pane_where_a_letter_answers_that_item() {
        let mut t = Tab::new("enter", 0);
        t.panel(Key::Down);
        assert_eq!(t.shown(), (16, 16));
        t.panel(Key::Enter);
        assert_eq!(t.calls(), "pane focus --direction down --pane w1:p1\n");
        assert!(t.panel.message.is_none());
        t.inbox(Key::Enter);
        assert!(t.answers.borrow().is_empty(), "enter never answers");
        t.inbox(Key::Char('r'));
        assert_eq!(*t.answers.borrow(), [(16, "retry".into())]);
        assert_eq!(t.shown(), (29, 29), "both go to the next item");
    }

    #[test]
    fn the_list_follows_the_inbox_pane_and_esc_goes_back_to_it() {
        let mut t = Tab::new("back", 0);
        t.inbox(Key::Down);
        assert_eq!(t.shown(), (16, 16));
        assert!(!t.inbox(Key::Esc), "the pane stays");
        assert_eq!(t.calls(), "pane focus --direction up --pane w1:p2\n");
        assert!(t.inbox(Key::Quit));
    }

    #[test]
    fn enter_from_the_panel_leaves_an_open_note_line() {
        let mut t = Tab::new("note", 0);
        t.inbox(Key::Char('n'));
        t.inbox(Key::Char('x'));
        t.panel(Key::Enter);
        assert!(t.inbox.draft.is_none());
        assert_eq!(t.inbox.note, "x");
    }

    #[test]
    fn without_a_focus_enter_names_the_command() {
        let mut t = Tab::new("stuck", 1);
        t.panel(Key::Enter);
        assert!(t.panel.message.as_deref().unwrap().starts_with("answer: "));
        assert!(!t.inbox(Key::Esc), "a failed move does not close the pane");
    }

    #[test]
    fn an_item_gone_on_a_refresh_moves_both_panes_to_the_same_next_one() {
        let mut t = Tab::new("gone", 0);
        t.panel(Key::Down);
        t.inbox.take_replaced();
        let mut board = demo::board();
        board.needs_you.retain(|n| n.id != 16);
        let mut items = demo::inbox();
        items.retain(|i| i.id != 16);
        // The panel refreshes first; the inbox pane still has the item.
        t.panel.set_data(board);
        t.inbox.sync();
        assert!(t.inbox.take_replaced(), "keys typed before are dropped");
        assert_eq!(t.shown(), (29, 29));
        t.inbox.set_data(items);
        Pane::sync(&mut t.panel);
        assert_eq!(t.shown(), (29, 29));
    }

    #[test]
    fn a_note_being_typed_does_not_turn_into_answers_when_its_item_goes() {
        let mut t = Tab::new("typing", 0);
        t.inbox(Key::Char('n'));
        t.inbox(Key::Char('a'));
        let mut items = demo::inbox();
        items.remove(0);
        t.inbox.set_data(items);
        assert_eq!(t.inbox.draft.as_deref(), Some(""));
        t.inbox(Key::Char('d'));
        assert!(t.answers.borrow().is_empty());
    }

    #[test]
    fn a_first_n_after_send_back_is_not_typed() {
        let answer: Answerer = Box::new(|_, _, note| match note {
            Some(_) => Ok(()),
            None => Err(b42_inbox::AnswerError::NoteRequired),
        });
        let mut p = InboxPane::new(demo::inbox(), answer);
        p.key(Key::Char('s'));
        for c in "nnot".chars() {
            p.key(Key::Char(c));
        }
        assert_eq!(p.draft.as_deref(), Some("not"));
    }
}
