//! The feature rail and spec panes of a feature workspace (G3 B4, SYS-42): `b42 feature <n>`
//! shows the feature's steps, its slices with their state and the `after` DAG; `b42 feature <n>
//! --spec` shows the spec of the slices that are being built. Both draw one [`FeatureView`].
//!
//! `ASSUMPTION`: `<n>` is the issue number of the feature, as in `docs/features/<n>/`.

use crate::model::Key;
use crate::render::{BLUE, DIM, GREEN, RED, YELLOW};
use ratatui::style::Color;

/// One feature with its slices, as of now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FeatureView {
    /// `demo#4`.
    pub reference: String,
    pub title: String,
    /// The feature's state as stored.
    pub state: String,
    /// The step of the feature lane it sits at (`building`), see `steps::feature_step`.
    pub step: Option<String>,
    pub slices: Vec<SliceLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SliceLine {
    pub id: String,
    pub title: String,
    pub after: Vec<String>,
    pub paths: Vec<String>,
    pub spec: String,
    pub state: String,
    pub pr: Option<i32>,
    /// What the slice lane notes while it waits or after an exception.
    pub detail: String,
}

impl SliceLine {
    pub fn color(&self) -> Color {
        match self.state.as_str() {
            "shipped" => GREEN,
            "testing" | "building" => YELLOW,
            "ready" | "green" | "queued" => BLUE,
            "exception" => RED,
            _ => DIM,
        }
    }

    /// A slice that is being built now.
    pub fn is_active(&self) -> bool {
        matches!(self.state.as_str(), "testing" | "building")
    }
}

impl FeatureView {
    pub fn shipped(&self) -> usize {
        self.slices.iter().filter(|s| s.state == "shipped").count()
    }

    /// The slices grouped by depth in the DAG: level 0 has no `after`, a slice sits one level
    /// below its deepest parent. An unknown parent or a cycle stops at the number of slices, so
    /// a broken plan still draws.
    pub fn levels(&self) -> Vec<Vec<&SliceLine>> {
        let n = self.slices.len();
        let depth = |s: &SliceLine| -> usize {
            let mut d = 0;
            let mut front: Vec<&SliceLine> = vec![s];
            while d < n {
                let parents: Vec<&SliceLine> = front
                    .iter()
                    .flat_map(|x| x.after.iter())
                    .filter_map(|a| self.slices.iter().find(|p| &p.id == a))
                    .collect();
                if parents.is_empty() {
                    break;
                }
                d += 1;
                front = parents;
            }
            d
        };
        let mut out: Vec<Vec<&SliceLine>> = Vec::new();
        for s in &self.slices {
            let d = depth(s);
            while out.len() <= d {
                out.push(Vec::new());
            }
            out[d].push(s);
        }
        out
    }

    /// The slices the spec pane shows: those being built; else the ones ready; else the first
    /// that is not shipped; else, for a finished feature, all of them.
    pub fn spec_slices(&self) -> Vec<&SliceLine> {
        let pick = |f: &dyn Fn(&SliceLine) -> bool| -> Vec<&SliceLine> {
            self.slices.iter().filter(|s| f(s)).collect()
        };
        let active = pick(&|s| s.is_active());
        if !active.is_empty() {
            return active;
        }
        let ready = pick(&|s| matches!(s.state.as_str(), "ready" | "green" | "queued"));
        if !ready.is_empty() {
            return ready;
        }
        match self.slices.iter().find(|s| s.state != "shipped") {
            Some(s) => vec![s],
            None => self.slices.iter().collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Steps, slices, DAG.
    #[default]
    Rail,
    /// The spec of the slices being built.
    Spec,
}

/// The pane: the data, the mode, the selected slice and the scroll of the spec.
#[derive(Debug, Clone, Default)]
pub struct FeatureApp {
    pub view: FeatureView,
    pub mode: Mode,
    pub selected: usize,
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
        self.selected = self.selected.min(self.view.slices.len().saturating_sub(1));
    }

    /// `true` to quit.
    pub fn key(&mut self, key: Key) -> bool {
        match (key, self.mode) {
            (Key::Quit | Key::Esc, _) => return true,
            (Key::Down, Mode::Rail) => {
                self.selected = (self.selected + 1).min(self.view.slices.len().saturating_sub(1));
            }
            (Key::Up, Mode::Rail) => self.selected = self.selected.saturating_sub(1),
            (Key::Down, Mode::Spec) => self.scroll += 1,
            (Key::Up, Mode::Spec) => self.scroll = self.scroll.saturating_sub(1),
            (Key::PageDown, Mode::Spec) => self.scroll += 10,
            (Key::PageUp, Mode::Spec) => self.scroll = self.scroll.saturating_sub(10),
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

/// A three-slice feature for tests and `--demo`: a and b are independent, c needs both.
pub fn demo() -> FeatureView {
    let s = |id: &str, title: &str, after: &[&str], state: &str, pr: Option<i32>| SliceLine {
        id: id.into(),
        title: title.into(),
        after: after.iter().map(|a| a.to_string()).collect(),
        paths: vec![format!("src/{id}.rs")],
        spec: format!("Slice {id}: {title}. It must be done when its tests pass."),
        state: state.into(),
        pr,
        detail: String::new(),
    };
    FeatureView {
        reference: "demo#4".into(),
        title: "Payment terms on an invoice".into(),
        state: "building".into(),
        step: Some("building".into()),
        slices: vec![
            s("a", "Due date", &[], "shipped", Some(12)),
            s("b", "Early payment amount", &[], "building", None),
            s("c", "Printout line", &["a", "b"], "waiting", None),
        ],
    }
}
