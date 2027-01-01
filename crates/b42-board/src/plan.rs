//! The data of the Plan tab (SYS-80, SYS-81, SYS-89): the roadmap, one row per milestone and the
//! columns done, now, next and later, and the selected feature both panes of the tab share.
//!
//! Nothing here is estimated. Features without a milestone sit in a last row `no milestone`, shown
//! only while it has a feature (owner decision 2026-12-25, G4 B6).

use crate::model::Key;
use b42_feature::names;
use b42_feature::requirements::Requirement;
use b42_feature::roadmap::Column;
use b42_store::agent_choice::{self, Target};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// The columns, from left to right.
pub const COLUMNS: [Column; 4] = [Column::Done, Column::Now, Column::Next, Column::Later];

/// How old the shared selection may get before a pane reads it again. With the loop's 100 ms
/// poll the other pane sees a change within 250 ms.
const SYNC: Duration = Duration::from_millis(120);

/// The word of a column.
pub fn column_name(column: Column) -> &'static str {
    match column {
        Column::Done => "done",
        Column::Now => "now",
        Column::Next => "next",
        Column::Later => "later",
    }
}

/// Every milestone, in number order, then the features without one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlanView {
    pub milestones: Vec<MilestoneNode>,
    /// The requirements the features fulfil and those linked from them, by the repository's
    /// name and the requirement's id.
    pub requirements: BTreeMap<(String, String), Requirement>,
    /// Every bug that is neither done nor dropped, in the order of the list `bugs`.
    pub bugs: Vec<Bug>,
    /// The agent chosen on a feature, a story or a bug itself (F407).
    pub agents: BTreeMap<Target, String>,
}

/// One line of the list `bugs`.
#[derive(Debug, Clone, PartialEq)]
pub struct Bug {
    /// The bug's row id, what `plan_view` holds.
    pub id: i64,
    /// The GitHub issue number: `#7`.
    pub issue: i32,
    /// `demo#7`.
    pub reference: String,
    pub title: String,
    /// The bug's state as stored.
    pub state: String,
    /// It is the bug put first.
    pub chosen: bool,
}

/// The name of the feature's repository.
pub(crate) fn repo_name(feature: &Feature) -> &str {
    feature.reference.rsplit_once(' ').map_or("", |(r, _)| r)
}

/// Untrusted text without its control characters.
pub(crate) fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

impl PlanView {
    /// Every feature, milestone by milestone.
    pub fn features(&self) -> impl Iterator<Item = &Feature> {
        self.milestones.iter().flat_map(|g| g.features.iter())
    }

    /// `F20`; with the repository (`demo F20`) once the roadmap holds more than one.
    pub fn short(&self, feature: &Feature) -> String {
        let mine = repo_name(feature);
        if self.features().all(|f| repo_name(f) == mine) {
            format!("F{}", feature.issue)
        } else {
            feature.reference.clone()
        }
    }

    /// `#7`; with the repository (`demo#7`) once the tab holds more than one.
    pub fn short_bug(&self, bug: &Bug) -> String {
        fn of(bug: &Bug) -> &str {
            bug.reference.rsplit_once('#').map_or("", |(r, _)| r)
        }
        let mine = of(bug);
        if self.features().all(|f| repo_name(f) == mine) && self.bugs.iter().all(|b| of(b) == mine)
        {
            format!("#{}", bug.issue)
        } else {
            bug.reference.clone()
        }
    }
}

/// A milestone with its features. `id` is `None` for the row `no milestone`.
#[derive(Debug, Clone, PartialEq)]
pub struct MilestoneNode {
    pub id: Option<i64>,
    pub name: String,
    pub demo: String,
    /// `open` or `closed`.
    pub state: String,
    pub features: Vec<Feature>,
}

impl MilestoneNode {
    /// `M1`, or `no milestone`.
    pub fn reference(&self) -> String {
        self.id
            .map_or_else(|| "no milestone".to_owned(), names::milestone)
    }

    /// The cards of one column, in the order they are shown: by place, then by number.
    pub fn cards(&self, column: Column) -> Vec<&Feature> {
        let mut cards: Vec<&Feature> = self
            .features
            .iter()
            .filter(|f| f.column == column)
            .collect();
        cards.sort_by_key(|f| (f.place, f.issue, f.id));
        cards
    }
}

/// One feature.
#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    /// The feature's row id, what `plan_view` holds.
    pub id: i64,
    /// The GitHub issue number: `F54`.
    pub issue: i32,
    pub reference: String,
    pub title: String,
    /// The feature's state as stored.
    pub state: String,
    pub column: Column,
    /// Its place in `next`, from 1, over all rows.
    pub place: Option<i64>,
    /// The day it was accepted (`We 23 Dec`).
    pub accepted_on: Option<String>,
    /// The first line of the issue body.
    pub about: String,
    pub stories: Vec<Story>,
    /// The ids of the requirements it fulfils: StR, then SYS, by number.
    pub requirements: Vec<String>,
    /// What a feature in `now` that stands at a gate or stopped waits for (#247).
    pub waits: Option<Waiting>,
}

/// What a feature in `shaped`, `cut` or `exception` waits for.
#[derive(Debug, Clone, PartialEq)]
pub enum Waiting {
    /// The owner: the open Inbox item with this number.
    Owner(i64),
    /// The daemon: the item is answered and the feature has not moved on yet.
    Answered,
    /// The Check step, which comes before the item is raised.
    Check {
        running: bool,
        /// Why the latest Check run failed, when it did.
        failed: Option<String>,
        /// Why no new run starts, and until when.
        held: Option<String>,
    },
}

/// One story of the feature's plan.
#[derive(Debug, Clone, PartialEq)]
pub struct Story {
    pub id: String,
    /// Its number in the plan (ADR-0020): `F54.2`.
    pub n: i32,
    pub title: String,
    /// The stories it comes after.
    pub after: Vec<String>,
    /// How many paths it touches.
    pub paths: usize,
    pub state: String,
}

impl Feature {
    pub fn shipped(&self) -> usize {
        self.stories.iter().filter(|s| s.state == "shipped").count()
    }
}

/// What the two panes of the Plan tab share: the one row of `plan_view`.
pub trait Shared {
    /// The id of the selected feature, if one is stored.
    fn selected(&mut self) -> anyhow::Result<Option<i64>>;
    /// Store the selected feature.
    fn select(&mut self, feature: i64) -> anyhow::Result<()>;
    /// The stored link in focus and the open window (`plan_view.link` and `open_window`).
    fn window(&mut self) -> anyhow::Result<(Option<String>, Option<String>)> {
        Ok((None, None))
    }
    /// Store the link in focus and the open window.
    fn set_window(&mut self, _link: Option<&str>, _open: Option<&str>) -> anyhow::Result<()> {
        Ok(())
    }
    /// The id of the selected bug (`plan_view.bug_id`), if one is stored.
    fn selected_bug(&mut self) -> anyhow::Result<Option<i64>> {
        Ok(None)
    }
    /// Store the selected bug instead of the selected feature. A pane selects only a bug that
    /// is stored, so without an own method the selection stays on the features.
    fn select_bug(&mut self, _bug: i64) -> anyhow::Result<()> {
        anyhow::bail!("this pane shares no bug")
    }
}

/// What the planning keys write through (arc42 05 "One rule for both ways in"): one method per
/// function the commands call. An error is a refusal.
pub trait Writer {
    /// `K`.
    fn earlier(&mut self, feature: i64) -> anyhow::Result<()>;
    /// `J`.
    fn later(&mut self, feature: i64) -> anyhow::Result<()>;
    /// `p` in `next`.
    fn park(&mut self, feature: i64) -> anyhow::Result<()>;
    /// `p` in `later`.
    fn release(&mut self, feature: i64) -> anyhow::Result<()>;
    /// `m` on a feature without a milestone.
    fn add(&mut self, milestone: i64, feature: i64) -> anyhow::Result<()>;
    /// `m` from one milestone to another.
    fn move_to(&mut self, milestone: i64, feature: i64) -> anyhow::Result<()>;
    /// `m` from the last milestone to none.
    fn remove(&mut self, feature: i64) -> anyhow::Result<()>;
    /// `n`.
    fn new_milestone(&mut self, name: &str, demo: &str) -> anyhow::Result<()>;
    /// `i`: the selected feature, whose repository takes the idea, and its milestone.
    fn new_idea(
        &mut self,
        feature: Option<i64>,
        milestone: Option<i64>,
        text: &str,
    ) -> anyhow::Result<()>;
    /// `a`: store the agent of the selected feature or bug; `None` clears it (F407).
    fn set_agent(&mut self, _target: &Target, _agent: Option<&str>) -> anyhow::Result<()> {
        anyhow::bail!("this pane chooses no agent")
    }
    /// `s` on a selected bug: put the bug with issue number `issue` of the repository named
    /// `repo` first, as `b42 bug start` does.
    fn start_bug(&mut self, _issue: i32, _repo: &str) -> anyhow::Result<()> {
        anyhow::bail!("this pane starts no bug")
    }
}

/// The repository (`owner/name`) a new idea goes to: the selected feature's, else the only
/// registered one, else a refusal.
pub async fn idea_repo(pool: &sqlx::PgPool, feature: Option<i64>) -> anyhow::Result<String> {
    if let Some(feature) = feature {
        let repo: Option<String> = sqlx::query_scalar(
            "select r.github from features f join repos r on r.id = f.repo_id where f.id = $1",
        )
        .bind(feature)
        .fetch_optional(pool)
        .await?;
        if let Some(repo) = repo {
            return Ok(repo);
        }
    }
    let mut repos: Vec<String> = sqlx::query_scalar("select github from repos order by id")
        .fetch_all(pool)
        .await?;
    if repos.len() != 1 {
        anyhow::bail!(
            "{} repositories are registered and no feature is selected",
            repos.len()
        );
    }
    Ok(repos.remove(0))
}

/// One action of the selected feature, as the pane `plan-selected` shows it.
pub struct Action {
    pub key: char,
    pub label: String,
    /// `false` when the feature's column does not allow it: the key then only says why.
    pub allowed: bool,
}

/// What `n` or `i` asks for.
enum Ask {
    Name,
    Demo {
        name: String,
    },
    /// The feature and milestone that were selected when `i` was pressed.
    Idea {
        feature: Option<i64>,
        milestone: Option<i64>,
    },
}

/// An open question and what is typed so far.
struct Asking {
    ask: Ask,
    typed: String,
}

/// Where a card stands: row, column and position in its cell.
#[derive(Clone, Copy)]
struct At {
    row: usize,
    column: usize,
    feature: i64,
}

/// What `j`, `k`, `h` or `l` moves to.
#[derive(Clone, Copy)]
enum To {
    Feature(i64),
    Bug(i64),
}

/// The state of a pane of the Plan tab: the data and the selection.
#[derive(Default)]
pub struct PlanApp {
    pub view: PlanView,
    selected: Option<i64>,
    /// The selected bug; while it is in the list, no feature is selected.
    bug: Option<i64>,
    pub message: Option<String>,
    shared: Option<Box<dyn Shared>>,
    read_at: Option<Instant>,
    writer: Option<Box<dyn Writer>>,
    asking: Option<Asking>,
    /// Why the last write was refused; unlike `message` it stays until the next key.
    refusal: Option<String>,
    /// A write went through and the data is not loaded again yet.
    written: bool,
    /// The id of the requirement link in focus.
    link: Option<String>,
    /// The id of the requirement whose window is open.
    open: Option<String>,
    /// The lines the window is scrolled down; drawing it limits this to its length.
    pub(crate) scroll: Cell<usize>,
    /// The link in focus moved and the window has not scrolled to it yet.
    pub(crate) reveal: Cell<bool>,
}

impl PlanApp {
    pub fn new(view: PlanView) -> PlanApp {
        PlanApp {
            view,
            ..Default::default()
        }
    }

    /// A pane that shares its selection through `shared`.
    pub fn with_shared(mut self, shared: Box<dyn Shared>) -> PlanApp {
        self.shared = Some(shared);
        self.read();
        self
    }

    /// A pane whose planning keys write through `writer`.
    pub fn with_writer(mut self, writer: Box<dyn Writer>) -> PlanApp {
        self.writer = Some(writer);
        self
    }

    /// `true` while `n` or `i` asks: every key is then part of the answer.
    pub fn asking(&self) -> bool {
        self.asking.is_some()
    }

    /// The open question and what is typed so far.
    pub fn question(&self) -> Option<(&'static str, &str)> {
        let asking = self.asking.as_ref()?;
        let question = match asking.ask {
            Ask::Name => "new milestone, name",
            Ask::Demo { .. } => "new milestone, demo sentence",
            Ask::Idea { .. } => "new idea, one line",
        };
        Some((question, &asking.typed))
    }

    /// What the pane has to say: a refusal, else its message.
    pub fn notice(&self) -> Option<&str> {
        self.refusal.as_deref().or(self.message.as_deref())
    }

    /// The milestone `m` moves to from `from`: the next in number order, then none, then the
    /// first. `None` when there is no milestone to move to or from.
    fn next_milestone(&self, from: Option<i64>) -> Option<Option<i64>> {
        let mut ids = self.view.milestones.iter().filter_map(|m| m.id);
        match from {
            Some(from) => Some(ids.find(|&id| id > from)),
            None => ids.next().map(Some),
        }
    }

    /// The six actions for the selected feature, in the order of the drawing.
    pub fn actions(&self) -> [Action; 6] {
        let selected = self.selected();
        let column = selected.map(|(_, f)| f.column);
        let to = selected.and_then(|(m, _)| self.next_milestone(m.id));
        let next = column == Some(Column::Next);
        let later = column == Some(Column::Later);
        let action = |key, label: &str, allowed| Action {
            key,
            label: label.to_owned(),
            allowed,
        };
        [
            action('K', "earlier", next),
            action('J', "later in the order", next),
            if later {
                action('p', "release: put it in next", true)
            } else {
                action('p', "park: put it in later", next)
            },
            Action {
                key: 'm',
                label: match to {
                    Some(Some(id)) => format!("move to {}", names::milestone(id)),
                    _ => "move to no milestone".to_owned(),
                },
                allowed: to.is_some() && column != Some(Column::Done),
            },
            action('n', "new milestone", true),
            action('i', "new idea", true),
        ]
    }

    /// Why `key` is not allowed for the selected feature; `None` without one.
    fn why_not(&self, key: char) -> Option<String> {
        let (_, feature) = self.selected()?;
        let name = self.view.short(feature);
        let column = column_name(feature.column);
        let why = match key {
            'K' | 'J' => "only features in next have an order",
            'p' => "p works only in next and later",
            'm' if feature.column == Column::Done => "its milestone stays",
            'm' => return Some(format!("{name} cannot move: there is no milestone")),
            _ => return None,
        };
        Some(format!("{name} is in {column}: {why}"))
    }

    /// Call the writer. Success makes the next [`PlanApp::sync`] reload; an error is shown.
    fn write(&mut self, call: impl FnOnce(&mut dyn Writer) -> anyhow::Result<()>) {
        let result = match self.writer.as_mut() {
            Some(writer) => call(writer.as_mut()),
            None => Err(anyhow::anyhow!("demo data: nothing is written")),
        };
        match result {
            Ok(()) => self.written = true,
            Err(e) => self.refusal = Some(format!("{e:#}").replace('\n', " ")),
        }
    }

    /// One planning key: `K`, `J`, `p`, `m`, `n` or `i`.
    fn plan(&mut self, key: char) {
        if !self.actions().iter().any(|a| a.key == key && a.allowed) {
            self.refusal = self.why_not(key);
            return;
        }
        let selected = self.selected();
        let feature = selected.map(|(_, f)| f.id);
        let milestone = selected.and_then(|(m, _)| m.id);
        let later = selected.is_some_and(|(_, f)| f.column == Column::Later);
        let ask = |ask| {
            Some(Asking {
                ask,
                typed: String::new(),
            })
        };
        match (key, feature) {
            ('n', _) => self.asking = ask(Ask::Name),
            ('i', _) => self.asking = ask(Ask::Idea { feature, milestone }),
            ('K', Some(f)) => self.write(|w| w.earlier(f)),
            ('J', Some(f)) => self.write(|w| w.later(f)),
            ('p', Some(f)) if later => self.write(|w| w.release(f)),
            ('p', Some(f)) => self.write(|w| w.park(f)),
            ('m', Some(f)) => match (milestone, self.next_milestone(milestone)) {
                (None, Some(Some(to))) => self.write(|w| w.add(to, f)),
                (Some(_), Some(Some(to))) => self.write(|w| w.move_to(to, f)),
                (Some(_), Some(None)) => self.write(|w| w.remove(f)),
                _ => {}
            },
            _ => {}
        }
    }

    /// The agent chosen on `target` itself.
    pub fn agent(&self, target: Target) -> Option<&str> {
        self.view.agents.get(&target).map(String::as_str)
    }

    /// `a`: the next agent of the selected bug or feature: none, claude, codex, kimi, none.
    /// ASSUMPTION: the tab selects no story, so a story's agent is chosen by the command.
    fn cycle_agent(&mut self) {
        let target = match (self.selected_bug(), self.selected()) {
            (Some(bug), _) => Target::Bug(bug.id),
            (None, Some((_, feature))) => Target::Feature(feature.id),
            (None, None) => return,
        };
        let next = agent_choice::next(self.agent(target.clone()));
        self.write(|w| w.set_agent(&target, next));
    }

    /// `s`: put the selected bug first. Without a selected bug it does nothing.
    fn start_bug(&mut self) {
        let Some(bug) = self.selected_bug() else {
            return;
        };
        let issue = bug.issue;
        let repo = bug
            .reference
            .rsplit_once('#')
            .map_or("", |(r, _)| r)
            .to_owned();
        self.write(|w| w.start_bug(issue, &repo));
    }

    /// A key while a question is open.
    fn answer(&mut self, key: Key) {
        let Some(mut asking) = self.asking.take() else {
            return;
        };
        match key {
            Key::Esc => return,
            Key::Char(c) => asking.typed.push(c),
            Key::Backspace => {
                asking.typed.pop();
            }
            Key::Enter => {
                let typed = asking.typed;
                match asking.ask {
                    Ask::Name => {
                        self.asking = Some(Asking {
                            ask: Ask::Demo { name: typed },
                            typed: String::new(),
                        });
                    }
                    Ask::Demo { name } => self.write(|w| w.new_milestone(&name, &typed)),
                    Ask::Idea { .. } if typed.trim().is_empty() => {
                        self.refusal = Some("the idea is empty".to_owned());
                    }
                    Ask::Idea { feature, milestone } => {
                        self.write(|w| w.new_idea(feature, milestone, &typed));
                    }
                }
                return;
            }
            _ => {}
        }
        self.asking = Some(asking);
    }

    pub fn set_data(&mut self, view: PlanView) {
        self.view = view;
        self.message = None;
    }

    /// Every card, row by row and column by column.
    fn places(&self) -> Vec<At> {
        let mut places = Vec::new();
        for (row, milestone) in self.view.milestones.iter().enumerate() {
            for (column, &c) in COLUMNS.iter().enumerate() {
                places.extend(milestone.cards(c).iter().map(|f| At {
                    row,
                    column,
                    feature: f.id,
                }));
            }
        }
        places
    }

    /// The selected card. Without a stored one, or with one that is not shown: the first card in
    /// `now`, else the first card.
    fn at(&self) -> Option<At> {
        let places = self.places();
        let by = |p: &&At| Some(p.feature) == self.selected;
        places
            .iter()
            .find(by)
            .or_else(|| places.iter().find(|p| COLUMNS[p.column] == Column::Now))
            .or(places.first())
            .copied()
    }

    /// Where the selected bug stands in the list.
    fn bug_at(&self) -> Option<usize> {
        self.view.bugs.iter().position(|b| Some(b.id) == self.bug)
    }

    /// The selected bug.
    pub fn selected_bug(&self) -> Option<&Bug> {
        self.bug_at().map(|i| &self.view.bugs[i])
    }

    /// The selected feature and its row; `None` while a bug is selected.
    pub fn selected(&self) -> Option<(&MilestoneNode, &Feature)> {
        if self.bug_at().is_some() {
            return None;
        }
        let at = self.at()?;
        let milestone = &self.view.milestones[at.row];
        let feature = milestone.features.iter().find(|f| f.id == at.feature)?;
        Some((milestone, feature))
    }

    /// `h`/`l`: the next column of the same row that has a card.
    fn across(&self, from: At, step: isize) -> Option<i64> {
        let mut column = from.column.checked_add_signed(step)?;
        while column < COLUMNS.len() {
            let found = self
                .places()
                .into_iter()
                .find(|p| p.row == from.row && p.column == column);
            if let Some(p) = found {
                return Some(p.feature);
            }
            column = column.checked_add_signed(step)?;
        }
        None
    }

    /// `j`/`k`: the card below or above in the same column, also in another row. When the column
    /// has none that way, a card of the next row that way that has one, in the nearest column
    /// (ties: the left one): its first card going down, its last going up.
    fn along(&self, from: At, step: isize) -> Option<i64> {
        let mut places = self.places();
        // Going up is going down the list backwards.
        if step < 0 {
            places.reverse();
        }
        let ahead = places
            .iter()
            .skip_while(|p| p.feature != from.feature)
            .skip(1);
        ahead
            .clone()
            .find(|p| p.column == from.column)
            .or_else(|| {
                ahead.filter(|p| p.row != from.row).min_by_key(|p| {
                    let row = p.row.abs_diff(from.row);
                    (row, p.column.abs_diff(from.column), p.column)
                })
            })
            .map(|p| p.feature)
    }

    /// The requirement `id` of the selected feature's repository.
    fn requirement(&self, id: &str) -> Option<&Requirement> {
        let (_, feature) = self.selected()?;
        let key = (repo_name(feature).to_owned(), id.to_owned());
        self.view.requirements.get(&key)
    }

    /// The requirements among `ids` that there is a copy of.
    fn known(&self, ids: &[String]) -> Vec<&Requirement> {
        ids.iter().filter_map(|id| self.requirement(id)).collect()
    }

    /// The requirements the selected feature fulfils.
    pub fn listed(&self) -> Vec<&Requirement> {
        self.selected()
            .map_or_else(Vec::new, |(_, f)| self.known(&f.requirements))
    }

    /// The requirement whose window is open.
    pub fn open_requirement(&self) -> Option<&Requirement> {
        self.requirement(self.open.as_deref()?)
    }

    /// The linked requirements of `requirement`, as its window shows them.
    pub fn linked(&self, requirement: &Requirement) -> Vec<&Requirement> {
        self.known(&requirement.links)
    }

    /// The id of the link in focus.
    pub fn focused_link(&self) -> Option<&str> {
        self.link.as_deref()
    }

    /// What `tab` goes through: the open window's links, else the selected feature's.
    fn links(&self) -> Vec<String> {
        let shown = match self.open_requirement() {
            Some(open) => self.linked(open),
            None => self.listed(),
        };
        shown.into_iter().map(|r| r.id.clone()).collect()
    }

    /// Take a link in focus and an open window, from a key or from the other pane.
    fn take_window(&mut self, link: Option<String>, open: Option<String>) {
        if open != self.open {
            self.scroll.set(0);
        }
        self.link = link;
        self.open = open;
        self.reveal.set(true);
    }

    /// Take them from a key and share them.
    fn show(&mut self, link: Option<String>, open: Option<String>) {
        self.take_window(link, open);
        if let Some(shared) = self.shared.as_mut() {
            if let Err(e) = shared.set_window(self.link.as_deref(), self.open.as_deref()) {
                self.message = Some(format!("window not shared: {e:#}"));
            }
            self.read_at = Some(Instant::now());
        }
    }

    /// `tab`, `enter`, and while a window is open `esc` and the movement keys; `true` when the
    /// key was one of these.
    fn window_key(&mut self, key: Key) -> bool {
        let open = self.open_requirement().is_some();
        match key {
            Key::Tab => {
                let links = self.links();
                let at = links.iter().position(|l| Some(l) == self.link.as_ref());
                let next = at.map_or(0, |i| i + 1);
                if let Some(to) = links.get(next).or(links.first()) {
                    self.show(Some(to.clone()), self.open.clone());
                }
            }
            Key::Enter => {
                if let Some(link) = self.link.clone().filter(|l| self.links().contains(l)) {
                    self.show(None, Some(link));
                }
            }
            Key::Esc if open => self.show(None, None),
            Key::Down if open => self.scroll.set(self.scroll.get().saturating_add(1)),
            Key::Up if open => self.scroll.set(self.scroll.get().saturating_sub(1)),
            Key::Char('h' | 'l') if open => {}
            _ => return false,
        }
        true
    }

    /// `true` to quit.
    pub fn key(&mut self, key: Key) -> bool {
        self.message = None;
        self.refusal = None;
        if self.asking() {
            self.answer(key);
            return false;
        }
        if self.window_key(key) {
            return false;
        }
        if matches!(key, Key::Quit | Key::Esc) {
            return true;
        }
        if let Key::Char(c @ ('K' | 'J' | 'p' | 'm' | 'n' | 'i')) = key {
            self.plan(c);
            return false;
        }
        if key == Key::Char('a') {
            self.cycle_agent();
            return false;
        }
        if key == Key::Char('s') {
            self.start_bug();
            return false;
        }
        if let Some(to) = self.target(key) {
            self.select(to);
        }
        false
    }

    /// Where a movement key leads. The list `bugs` comes after the cards: `j` with no card
    /// below reaches its first bug, `k` on that bug goes back to the feature.
    fn target(&self, key: Key) -> Option<To> {
        let bugs = &self.view.bugs;
        if let Some(i) = self.bug_at() {
            let bug = |i: usize| bugs.get(i).map(|b| To::Bug(b.id));
            return match key {
                Key::Down => bug(i + 1),
                Key::Up => match i.checked_sub(1) {
                    Some(above) => bug(above),
                    // The feature selected before, else the last card.
                    None => {
                        let places = self.places();
                        places
                            .iter()
                            .find(|p| Some(p.feature) == self.selected)
                            .or(places.last())
                            .map(|p| To::Feature(p.feature))
                    }
                },
                _ => None,
            };
        }
        let first_bug = || bugs.first().map(|b| To::Bug(b.id));
        let Some(from) = self.at() else {
            return first_bug().filter(|_| key == Key::Down);
        };
        let feature = |id: Option<i64>| id.map(To::Feature);
        match key {
            Key::Down => feature(self.along(from, 1)).or_else(first_bug),
            Key::Up => feature(self.along(from, -1)),
            Key::Char('l') => feature(self.across(from, 1)),
            Key::Char('h') => feature(self.across(from, -1)),
            _ => None,
        }
    }

    /// Select from a key and share it. A bug that cannot be stored is not selected.
    fn select(&mut self, to: To) {
        if let Some(shared) = self.shared.as_mut() {
            let stored = match to {
                To::Feature(id) => shared.select(id),
                To::Bug(id) => shared.select_bug(id),
            };
            self.read_at = Some(Instant::now());
            if let Err(e) = stored {
                self.message = Some(format!("selection not shared: {e:#}"));
                if matches!(to, To::Bug(_)) {
                    return;
                }
            }
        }
        match to {
            To::Feature(id) => {
                self.selected = Some(id);
                self.bug = None;
            }
            To::Bug(id) => self.bug = Some(id),
        }
        // The links were the other feature's.
        if self.link.is_some() || self.open.is_some() {
            self.show(None, None);
        }
    }

    /// Read what the panes share; `true` when the selection changed.
    fn read(&mut self) -> bool {
        let Some(shared) = self.shared.as_mut() else {
            return false;
        };
        self.read_at = Some(Instant::now());
        let selected = shared.selected();
        let bug = shared.selected_bug();
        match shared.window() {
            Ok((link, open)) if (&link, &open) != (&self.link, &self.open) => {
                self.take_window(link, open);
            }
            Ok(_) => {}
            Err(e) => self.message = Some(format!("window not read: {e:#}")),
        }
        let mut changed = false;
        match selected {
            Ok(Some(id)) if self.selected != Some(id) => {
                self.selected = Some(id);
                changed = true;
            }
            Ok(_) => {}
            Err(e) => self.message = Some(format!("selection not read: {e:#}")),
        }
        match bug {
            Ok(bug) if bug != self.bug => {
                self.bug = bug;
                changed = true;
            }
            Ok(_) => {}
            Err(e) => self.message = Some(format!("selection not read: {e:#}")),
        }
        changed
    }

    /// Take the other pane's selection; `true` when the data must be loaded again: after a write,
    /// or when the selection is a feature or bug this pane does not have yet.
    pub fn sync(&mut self) -> bool {
        if std::mem::take(&mut self.written) {
            return true;
        }
        if self.read_at.is_some_and(|t| t.elapsed() < SYNC) || !self.read() {
            return false;
        }
        match self.bug {
            Some(_) => self.bug_at().is_none(),
            None => !self.view.features().any(|f| Some(f.id) == self.selected),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn issue(app: &PlanApp) -> i32 {
        app.selected().unwrap().1.issue
    }

    #[test]
    fn a_move_without_a_card_that_way_stays_and_new_data_keeps_the_selection() {
        let mut app = PlanApp::new(demo::plan());
        app.key(Key::Up);
        assert_eq!(issue(&app), 20);
        app.key(Key::Down);
        app.set_data(demo::plan());
        assert_eq!(issue(&app), 21);
        assert!(app.key(Key::Quit));
    }

    #[test]
    fn an_empty_plan_has_no_selection_and_keys_do_not_panic() {
        let mut app = PlanApp::new(PlanView::default());
        for k in [Key::Down, Key::Up, Key::Char('h'), Key::Char('l')] {
            assert!(!app.key(k));
        }
        assert!(app.selected().is_none());
    }

    #[test]
    fn the_repository_is_named_once_there_are_two() {
        let mut view = demo::plan();
        let first = view.milestones[0].features[0].clone();
        assert!(view.short(&first).starts_with('F'));
        view.milestones[1].features[0].reference = "other F21".into();
        assert_eq!(view.short(&first), first.reference);
    }
}
