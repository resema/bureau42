//! The feature rail and spec panes of a feature workspace (G3 B4, SYS-42): `b42 feature <n>`
//! shows the feature's steps, its stories with their state and the `after` DAG; `b42 feature <n>
//! --spec` shows the spec of the stories that are being built. Both draw one [`FeatureView`].
//!
//! `ASSUMPTION`: `<n>` is the issue number of the feature, as in `docs/features/<n>/`.

use crate::model::Key;
use crate::render::{BLUE, DIM, GREEN, RED, YELLOW};
use ratatui::style::Color;

/// The depth of each story `(id, after)` in the build order: 0 has no `after`, a story sits one
/// level below its deepest parent. An unknown parent or a cycle stops at the number of stories,
/// so a broken plan still draws.
pub fn depths(stories: &[(&str, &[String])]) -> Vec<usize> {
    let n = stories.len();
    stories
        .iter()
        .map(|s| {
            let mut d = 0;
            let mut front = vec![*s];
            while d < n {
                let parents: Vec<_> = front
                    .iter()
                    .flat_map(|x| x.1.iter())
                    .filter_map(|a| stories.iter().find(|p| p.0 == a).copied())
                    .collect();
                if parents.is_empty() {
                    break;
                }
                d += 1;
                front = parents;
            }
            d
        })
        .collect()
}

/// One feature with its stories, as of now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FeatureView {
    /// `demo F4`.
    pub reference: String,
    pub issue: i32,
    pub title: String,
    /// The feature's state as stored.
    pub state: String,
    /// The step of the feature lane it sits at (`building`), see `steps::feature_step`.
    pub step: Option<String>,
    /// The agent chosen for the feature (F407).
    pub agent: Option<String>,
    pub stories: Vec<StoryLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoryLine {
    pub id: String,
    /// Its number in the plan: `F4.2` (ADR-0020).
    pub n: i32,
    pub title: String,
    pub after: Vec<String>,
    pub paths: Vec<String>,
    pub spec: String,
    pub state: String,
    pub pr: Option<i32>,
    /// What the story lane notes while it waits or after an exception.
    pub detail: String,
    /// `never:` paths that apply to the story. ASSUMPTION: the policy is not read by the pane;
    /// the loader leaves it empty and the pane omits the line.
    pub never: Vec<String>,
    /// The story's step runs, oldest first.
    pub handoffs: Vec<Handoff>,
    /// The agent chosen for the story itself (F407).
    pub agent: Option<String>,
}

/// One step run of a story, as a line of the spec pane: `build running · run 51`.
#[derive(Debug, Clone, PartialEq)]
pub struct Handoff {
    pub step: String,
    pub note: String,
    pub run: i64,
}

impl StoryLine {
    pub fn color(&self) -> Color {
        match self.state.as_str() {
            "shipped" | "satisfied" => GREEN,
            "testing" | "building" => YELLOW,
            "ready" | "green" | "queued" => BLUE,
            "exception" => RED,
            _ => DIM,
        }
    }

    /// A story that is being built now.
    pub fn is_active(&self) -> bool {
        matches!(self.state.as_str(), "testing" | "building")
    }
}

impl FeatureView {
    /// Stories being built now.
    pub fn active(&self) -> usize {
        self.stories.iter().filter(|s| s.is_active()).count()
    }

    pub fn shipped(&self) -> usize {
        self.stories.iter().filter(|s| s.state == "shipped").count()
    }

    /// Stories whose behaviour was already on the default branch (no pull request).
    pub fn satisfied(&self) -> usize {
        self.stories
            .iter()
            .filter(|s| s.state == "satisfied")
            .count()
    }

    /// The stories grouped by depth in the DAG, see [`depths`].
    pub fn levels(&self) -> Vec<Vec<&StoryLine>> {
        let depths = depths(
            &self
                .stories
                .iter()
                .map(|s| (s.id.as_str(), s.after.as_slice()))
                .collect::<Vec<_>>(),
        );
        let mut out: Vec<Vec<&StoryLine>> = Vec::new();
        for (s, d) in self.stories.iter().zip(depths) {
            while out.len() <= d {
                out.push(Vec::new());
            }
            out[d].push(s);
        }
        out
    }

    /// The stories the spec pane shows: those being built; else the ones ready; else the first
    /// that is not shipped; else, for a finished feature, all of them.
    pub fn spec_stories(&self) -> Vec<&StoryLine> {
        let pick = |f: &dyn Fn(&StoryLine) -> bool| -> Vec<&StoryLine> {
            self.stories.iter().filter(|s| f(s)).collect()
        };
        let active = pick(&|s| s.is_active());
        if !active.is_empty() {
            return active;
        }
        let ready = pick(&|s| matches!(s.state.as_str(), "ready" | "green" | "queued"));
        if !ready.is_empty() {
            return ready;
        }
        match self
            .stories
            .iter()
            .find(|s| !matches!(s.state.as_str(), "shipped" | "satisfied"))
        {
            Some(s) => vec![s],
            None => self.stories.iter().collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Steps, stories, DAG.
    #[default]
    Rail,
    /// The spec of the stories being built.
    Spec,
}

/// The pane: the data, the mode and the scroll.
#[derive(Debug, Clone, Default)]
pub struct FeatureApp {
    pub view: FeatureView,
    pub mode: Mode,
    pub scroll: usize,
    pub message: Option<String>,
}

impl FeatureApp {
    pub fn new(view: FeatureView, mode: Mode) -> FeatureApp {
        FeatureApp {
            view,
            mode,
            ..Default::default()
        }
    }

    pub fn set_data(&mut self, view: FeatureView) {
        self.view = view;
        self.message = None;
    }

    /// `true` to quit.
    pub fn key(&mut self, key: Key) -> bool {
        match key {
            Key::Quit | Key::Esc => return true,
            Key::Down => self.scroll += 1,
            Key::Up => self.scroll = self.scroll.saturating_sub(1),
            Key::PageDown => self.scroll += 10,
            Key::PageUp => self.scroll = self.scroll.saturating_sub(10),
            _ => {}
        }
        false
    }
}

/// Break `text` into lines of at most `width` columns, at spaces; a blank line stays one.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let mut word = word.to_owned();
            while word.chars().count() > width {
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                out.push(word.chars().take(width).collect());
                word = word.chars().skip(width).collect();
            }
            let need = line.chars().count() + usize::from(!line.is_empty()) + word.chars().count();
            if need > width && !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&word);
        }
        out.push(line);
    }
    out
}

/// The feature of the look test's reference (`feature-tab.png`): fee-type and fee-totals are
/// independent, fee-render needs both.
pub fn demo() -> FeatureView {
    let s =
        |n: i32, id: &str, title: &str, after: &[&str], state: &str, pr: Option<i32>| StoryLine {
            id: id.into(),
            n,
            title: title.into(),
            after: after.iter().map(|a| a.to_string()).collect(),
            paths: vec![],
            spec: String::new(),
            state: state.into(),
            pr,
            detail: String::new(),
            never: vec![],
            handoffs: vec![],
            agent: None,
        };
    let mut fee_type = s(
        1,
        "fee-type",
        "a gift wrapping fee type",
        &[],
        "building",
        None,
    );
    fee_type.paths = vec![
        "invoice/fees.py".into(),
        "tests/test_gift_wrap_fee.py".into(),
    ];
    fee_type.never = vec!["invoice/vat.py".into()];
    fee_type.spec = "- an invoice can carry one gift wrapping fee\n\
                     - the fee has a net amount and the invoice VAT rate\n\
                     - a second fee is refused with a clear error"
        .into();
    let h = |step: &str, note: &str, run| Handoff {
        step: step.into(),
        note: note.into(),
        run,
    };
    fee_type.handoffs = vec![
        h("test", "3 tests red on CI", 49),
        h("build", "running", 51),
    ];
    FeatureView {
        reference: "demo F28".into(),
        issue: 28,
        title: "gift wrapping fee on an invoice".into(),
        state: "building".into(),
        step: Some("building".into()),
        agent: None,
        stories: vec![
            fee_type,
            s(
                2,
                "fee-totals",
                "totals with the fee",
                &[],
                "shipped",
                Some(36),
            ),
            s(
                3,
                "fee-render",
                "print the fee line",
                &["fee-type", "fee-totals"],
                "waiting",
                None,
            ),
        ],
    }
}
