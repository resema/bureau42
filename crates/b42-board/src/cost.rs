//! The cost pane's data (SYS-45): what the step runs cost, in pu and in dollars, today, since
//! the demo reset and this month, the plan window, one row per step kind, and one row per
//! container (step run), newest first. Everything comes from Postgres; [`build`] is pure.
//!
//! ## Money
//!
//! Tokens are `tokens_in + tokens_out + cache_read + cache_write` of a step run. A run's
//! cost is its `plan_usage` in pu; dollars are `pu x` [`USD_PER_PU`]; the share of the budget
//! is dollars over [`BUDGET_USD`]. Both figures were confirmed by the owner on 2026-12-24.
//!
//! The plan window comes from [`b42_store::usage::PlanWindow`], the same figures the usage
//! guard (SYS-38) uses.
//!
//! Billed runs cost dollars, not pu (#190): [`AgentLimit`] holds their spend and budgets, and none of
//! it is added to the figures above.
//!
//! `ASSUMPTION`: CI minutes and the cost of sessions outside bureau42 (the orchestrator, the
//! board chat) are not recorded yet; their rows say so. The merge queue costs no tokens itself.

use crate::model::Key;
use b42_store::usage::PlanWindow;

/// Dollars per pu (owner, 2026-12-24).
pub const USD_PER_PU: f64 = 4.0;
/// The monthly budget in dollars (owner, 2026-12-24).
pub const BUDGET_USD: f64 = 200.0;

/// Dollars for `pu`.
pub fn usd(pu: f64) -> f64 {
    pu * USD_PER_PU
}

/// Share of the monthly budget that `usd` is, in percent.
pub fn budget_pct(usd: f64) -> f64 {
    usd / BUDGET_USD * 100.0
}

/// `0.073`: pu with three decimals.
pub fn fmt_pu(pu: f64) -> String {
    format!("{pu:.3}")
}

/// `0.95`: pu with two decimals, for the totals.
pub fn fmt_pu2(pu: f64) -> String {
    format!("{pu:.2}")
}

/// `$0.29`.
pub fn fmt_usd(pu: f64) -> String {
    format!("${:.2}", usd(pu))
}

/// `0.15 %`: the share of the budget that `pu` costs.
pub fn fmt_pct(pu: f64) -> String {
    format!("{:.2} %", budget_pct(usd(pu)))
}

/// `1.4k`, `0.5k`, `1.2M`, or the number itself below five hundred.
pub fn fmt_tokens(n: i64) -> String {
    match n {
        n if n < 500 => n.to_string(),
        n if n < 1_000_000 => format!("{:.1}k", n as f64 / 1_000.0),
        n => format!("{:.1}M", n as f64 / 1_000_000.0),
    }
}

/// `2:23`: wall seconds as minutes and seconds.
pub fn fmt_wall(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Tokens of a run: the four counters added; `None` when none of them was recorded.
pub fn tokens(parts: [Option<i64>; 4]) -> Option<i64> {
    parts
        .iter()
        .any(Option::is_some)
        .then(|| parts.iter().map(|p| p.unwrap_or(0)).sum())
}

/// The step kinds the schema allows, in the order the pane shows them, with what each does.
/// A kind the database holds that is not listed here comes after them, by name.
pub const KINDS: [(&str, &str); 7] = [
    ("shape", "intent, StR, SYS, acceptance demo"),
    ("design", "arc42 sections and ADRs"),
    ("cut", "stories.toml"),
    ("check", "reviews before T1 and T2 (ADR-0011)"),
    ("rebase", "merges main into a design PR"),
    ("reproduce", "bug lane: failing test"),
    ("fix", "bug lane: the fix"),
];

/// How a step run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Running,
    Ok,
    /// Failed, with the reason (`agent-error`, `infra`, ...).
    Failed(String),
    /// The daemon found its container gone (ADR-0010).
    Lost,
}

impl Outcome {
    pub fn of(status: &str, exit_reason: Option<&str>) -> Outcome {
        match (status, exit_reason) {
            ("running", _) => Outcome::Running,
            ("succeeded", _) => Outcome::Ok,
            (_, Some("lost")) => Outcome::Lost,
            (_, Some(r)) if !r.is_empty() => Outcome::Failed(r.to_owned()),
            _ => Outcome::Failed("failed".into()),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Outcome::Running => "running",
            Outcome::Ok => "ok",
            Outcome::Failed(r) => r,
            Outcome::Lost => "lost",
        }
    }
}

/// An agent’s spend of this month and of today against the budgets (#190), in dollars.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentLimit {
    pub agent: String,
    pub plan: Option<b42_store::usage::RunWindow>,
    pub month_usd: f64,
    pub day_usd: f64,
    pub month_budget_usd: f64,
    /// `None`: no daily budget is set.
    pub day_budget_usd: Option<f64>,
}

impl AgentLimit {
    /// Whether the spend used up a budget, so that new runs wait.
    pub fn full(&self) -> bool {
        if let Some(plan) = self.plan {
            return plan.held();
        }
        self.month_usd >= self.month_budget_usd
            || self.day_budget_usd.is_some_and(|b| self.day_usd >= b)
    }

    /// `codex month $1.25 of $10.00 · today $1.25 of $1.00 (runs wait)`.
    pub fn text(&self) -> String {
        if let Some(plan) = self.plan {
            let mut text = plan.text(&self.agent);
            if plan.held() {
                text.push_str(" (runs wait)");
            }
            return text;
        }
        let part = |spend: f64, budget: Option<f64>| match budget {
            Some(b) if spend >= b => format!("${spend:.2} of ${b:.2} (runs wait)"),
            Some(b) => format!("${spend:.2} of ${b:.2}"),
            None => format!("${spend:.2}"),
        };
        format!(
            "{} month {} · today {}",
            self.agent,
            part(self.month_usd, Some(self.month_budget_usd)),
            part(self.day_usd, self.day_budget_usd)
        )
    }
}

/// A step run as the database holds it, with the owner it belongs to.
#[derive(Debug, Clone)]
pub struct RunInput {
    pub id: i64,
    /// Start time, `HH:MM` in the host's time zone.
    pub started: String,
    pub step: String,
    /// `demo F30` of the feature, `demo F30.2` of a story, `demo#16` of a bug.
    pub reference: Option<String>,
    pub title: String,
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
    pub cache_read: Option<i64>,
    pub cache_write: Option<i64>,
    pub plan_usage: Option<f64>,
    pub wall_s: Option<f64>,
    pub status: String,
    pub exit_reason: Option<String>,
    pub model: Option<String>,
    pub has_transcript: bool,
    /// The handoff of the run's feature or bug when this run is the newest of the step that
    /// wrote it; empty otherwise.
    pub handoff: String,
    /// The CLI it ran on, `claude` or `codex`; `None` in the `--demo` data.
    pub cli: Option<String>,
    /// A billed run's dollars; `None` for a Claude run.
    pub cost_usd: Option<f64>,
    /// Whether `cost_usd` is an estimate.
    pub cost_estimated: bool,
}

/// One step kind's runs of today.
#[derive(Debug, Clone)]
pub struct KindInput {
    pub step: String,
    pub count: i64,
    pub tokens: i64,
    pub pu: f64,
}

/// CI minutes of today and the free minutes a month. `ASSUMPTION`: nothing records them yet, so
/// the loader sends `None`; the `--demo` data has a sample.
#[derive(Debug, Clone, PartialEq)]
pub struct CiToday {
    pub minutes: i64,
    pub free_per_month: i64,
    pub sample: bool,
}

/// A row of the kinds table that is not a step kind (CI, the merge queue, sessions), when its
/// figures are known. Without one the pane shows the row as "not recorded yet".
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraKind {
    pub kind: String,
    pub what: String,
    pub count: i64,
    /// What it used, as text: `27 min`, `1.2M tok`.
    pub usage: String,
    pub pu: f64,
    pub sample: bool,
}

/// What the loader reads.
#[derive(Debug, Clone)]
pub struct CostInput {
    pub today_pu: f64,
    pub month_pu: f64,
    /// Every step run in the database (since the demo reset).
    pub all_pu: f64,
    pub all_runs: i64,
    pub all_features: i64,
    /// Plan usage of the features that reached `planned`, and how many there are.
    pub planned_pu: f64,
    pub planned_features: i64,
    /// Plan usage of the runs in flight.
    pub running_pu: f64,
    pub window: PlanWindow,
    /// Empty for demo data.
    pub agents: Vec<AgentLimit>,
    pub kinds: Vec<KindInput>,
    pub ci: Option<CiToday>,
    pub extra_kinds: Vec<ExtraKind>,
    /// Newest first.
    pub runs: Vec<RunInput>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KindRow {
    pub kind: String,
    pub what: String,
    pub count: i64,
    pub tokens: i64,
    pub pu: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunRow {
    pub id: i64,
    pub time: String,
    pub step: String,
    /// `demo F30 percent discount line`.
    pub task: String,
    pub tokens: Option<i64>,
    pub pu: Option<f64>,
    pub wall_s: Option<f64>,
    pub outcome: Outcome,
    pub model: Option<String>,
    pub has_transcript: bool,
    pub handoff: String,
    pub cli: Option<String>,
    pub cost_usd: Option<f64>,
    pub cost_estimated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CostView {
    pub today_pu: f64,
    pub month_pu: f64,
    pub all_pu: f64,
    pub all_runs: i64,
    pub all_features: i64,
    /// Average pu of a feature that reached `planned`, and how many that is.
    pub per_feature: Option<(f64, i64)>,
    pub running_pu: f64,
    pub window: PlanWindow,
    pub agents: Vec<AgentLimit>,
    pub kinds: Vec<KindRow>,
    pub ci: Option<CiToday>,
    pub extra_kinds: Vec<ExtraKind>,
    pub runs: Vec<RunRow>,
}

impl Default for CostView {
    fn default() -> CostView {
        build(CostInput {
            today_pu: 0.0,
            month_pu: 0.0,
            all_pu: 0.0,
            all_runs: 0,
            all_features: 0,
            planned_pu: 0.0,
            planned_features: 0,
            running_pu: 0.0,
            window: PlanWindow::unread(0.0, b42_store::usage::DEFAULT_WINDOW_PU),
            agents: vec![],
            ci: None,
            extra_kinds: vec![],
            kinds: vec![],
            runs: vec![],
        })
    }
}

fn kind_rank(step: &str) -> (usize, String) {
    let at = KINDS.iter().position(|(k, _)| *k == step);
    (at.unwrap_or(KINDS.len()), step.to_owned())
}

/// The view: every schema kind has a row (an empty one is shown dim), runs keep their order.
pub fn build(i: CostInput) -> CostView {
    let mut kinds: Vec<KindRow> = KINDS
        .iter()
        .map(|(k, what)| KindRow {
            kind: (*k).to_owned(),
            what: (*what).to_owned(),
            count: 0,
            tokens: 0,
            pu: 0.0,
        })
        .collect();
    for k in &i.kinds {
        match kinds.iter_mut().find(|r| r.kind == k.step) {
            Some(r) => {
                r.count = k.count;
                r.tokens = k.tokens;
                r.pu = k.pu;
            }
            None => kinds.push(KindRow {
                kind: k.step.clone(),
                what: String::new(),
                count: k.count,
                tokens: k.tokens,
                pu: k.pu,
            }),
        }
    }
    kinds.sort_by_key(|r| kind_rank(&r.kind));
    // The bug lane is one row: its two steps count together.
    if let (Some(f), Some(r)) = (
        kinds.iter().position(|r| r.kind == "fix"),
        kinds.iter().position(|r| r.kind == "reproduce"),
    ) {
        let repro = kinds.remove(r);
        let f = if r < f { f - 1 } else { f };
        let lane = &mut kinds[f];
        lane.kind = "fix · reproduce".into();
        lane.what = "bug lane".into();
        lane.count += repro.count;
        lane.tokens += repro.tokens;
        lane.pu += repro.pu;
    }
    let runs = i
        .runs
        .into_iter()
        .map(|r| {
            let task = match (&r.reference, r.title.is_empty()) {
                (Some(x), false) => format!("{x} {}", r.title),
                (Some(x), true) => x.clone(),
                (None, _) => r.title.clone(),
            };
            RunRow {
                id: r.id,
                time: r.started,
                step: r.step,
                task,
                tokens: tokens([r.tokens_in, r.tokens_out, r.cache_read, r.cache_write]),
                pu: r.plan_usage,
                wall_s: r.wall_s,
                outcome: Outcome::of(&r.status, r.exit_reason.as_deref()),
                model: r.model,
                has_transcript: r.has_transcript,
                handoff: r.handoff,
                cli: r.cli,
                cost_usd: r.cost_usd,
                cost_estimated: r.cost_estimated,
            }
        })
        .collect();
    CostView {
        today_pu: i.today_pu,
        month_pu: i.month_pu,
        all_pu: i.all_pu,
        all_runs: i.all_runs,
        all_features: i.all_features,
        per_feature: (i.planned_features > 0)
            .then(|| (i.planned_pu / i.planned_features as f64, i.planned_features)),
        running_pu: i.running_pu,
        window: i.window,
        agents: i.agents,
        kinds,
        ci: i.ci,
        extra_kinds: i.extra_kinds,
        runs,
    }
}

impl CostView {
    /// The one line of the runs tab: `cost  today 0.95 pu · $3.80   plan window 38 % · runs
    /// wait at 85 %   running now 0.07 pu   4 data ›`. CI is left out until it is recorded.
    pub fn line(&self) -> String {
        line_with_agents(self.today_pu, self.running_pu, &self.window, &self.agents)
    }
}

/// [`line`] without a Codex part.
pub fn line(today_pu: f64, running_pu: f64, w: &PlanWindow) -> String {
    line_with_agents(today_pu, running_pu, w, &[])
}

/// See [`CostView::line`]; the loader of `b42 cost --line` has only these four figures.
pub fn line_with_agents(
    today_pu: f64,
    running_pu: f64,
    w: &PlanWindow,
    agents: &[AgentLimit],
) -> String {
    let pct = format!("{:.0} % ({})", w.share() * 100.0, w.source.label());
    let win = if let Some(week) = w.week_hold() {
        // #233: named before the other holds, it usually ends last.
        let used = w.claude_pct.map_or(String::new(), |_| format!("{pct} · "));
        let hit = w
            .usage_limit
            .as_ref()
            .map_or("", |_| "Claude usage limit hit · ");
        let unread = w.unread.as_ref().map_or(String::new(), |why| {
            format!(" · usage cannot be read: {why}")
        });
        format!(
            "{used}{hit}{week} · runs wait, free {}{unread}",
            week.frees_at
        )
    } else if w.usage_limit.is_some() {
        // #159: the hold stands with or without a reading; no share is shown without one.
        let used = w.claude_pct.map_or(String::new(), |_| format!("{pct} · "));
        let free = w
            .frees_at
            .as_ref()
            .map_or(String::new(), |t| format!(", free {t}"));
        let unread = w.unread.as_ref().map_or(String::new(), |why| {
            format!(" · usage cannot be read: {why}")
        });
        format!("{used}Claude usage limit hit · runs wait{free}{unread}")
    } else if w.claude_pct.is_none() {
        match &w.unread {
            Some(why) => format!("unknown · runs wait, usage cannot be read: {why}"),
            None => "not read".to_owned(),
        }
    } else if w.held() {
        match &w.frees_at {
            Some(t) => format!("{pct} · runs wait, free {t}"),
            None => format!("{pct} · runs wait"),
        }
    } else {
        let frees = w
            .frees_at
            .as_ref()
            .map_or(String::new(), |t| format!(" · frees {t}"));
        format!("{pct}{frees} · runs wait at {:.0} %", w.limit * 100.0)
    };
    let limits: String = agents.iter().map(|a| format!("   {}", a.text())).collect();
    format!(
        "cost  today {today_pu:.2} pu · ${:.2}   plan window {win}   running now {running_pu:.2} pu{limits}   4 data ›",
        usd(today_pu)
    )
}

/// The pane: the data and the selected run.
#[derive(Debug, Clone, Default)]
pub struct CostApp {
    pub view: CostView,
    pub selected: usize,
    pub scroll: usize,
    pub message: Option<String>,
}

/// Lines a page key scrolls the handoff.
const PAGE: usize = 5;

impl CostApp {
    pub fn new(view: CostView) -> CostApp {
        CostApp {
            view,
            ..Default::default()
        }
    }

    pub fn current(&self) -> Option<&RunRow> {
        self.view.runs.get(self.selected)
    }

    pub fn set_data(&mut self, view: CostView) {
        // Keep the selection on the same run when the list changes.
        let id = self.current().map(|r| r.id);
        self.view = view;
        self.message = None;
        if let Some(at) = id.and_then(|n| self.view.runs.iter().position(|r| r.id == n)) {
            self.selected = at;
        }
        self.selected = self.selected.min(self.view.runs.len().saturating_sub(1));
    }

    /// `true` to quit.
    pub fn key(&mut self, key: Key) -> bool {
        match key {
            Key::Quit | Key::Esc => return true,
            Key::Down => {
                self.selected = (self.selected + 1).min(self.view.runs.len().saturating_sub(1));
                self.scroll = 0;
            }
            Key::Up => {
                self.selected = self.selected.saturating_sub(1);
                self.scroll = 0;
            }
            Key::PageDown => self.scroll += PAGE,
            Key::PageUp => self.scroll = self.scroll.saturating_sub(PAGE),
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn run(id: i64, step: &str) -> RunInput {
        RunInput {
            id,
            started: "12:41".into(),
            step: step.into(),
            reference: Some("demo F30".into()),
            title: "percent discount line".into(),
            tokens_in: Some(13),
            tokens_out: Some(1000),
            cache_read: Some(300),
            cache_write: Some(87),
            plan_usage: Some(0.1),
            wall_s: Some(143.0),
            status: "succeeded".into(),
            exit_reason: None,
            model: Some("claude-sonnet-5-5".into()),
            has_transcript: true,
            handoff: String::new(),
            cli: None,
            cost_usd: None,
            cost_estimated: false,
        }
    }

    #[test]
    fn cost_money_is_four_dollars_per_pu_of_a_200_dollar_budget() {
        assert_eq!(usd(0.95), 3.8);
        assert_eq!(budget_pct(usd(0.5)), 1.0);
        assert_eq!(fmt_usd(0.95), "$3.80");
        assert_eq!(fmt_pct(0.073), "0.15 %");
        assert_eq!(fmt_pu(0.0730), "0.073");
    }

    #[test]
    fn cost_tokens_add_the_four_counters_and_none_stays_none() {
        assert_eq!(
            tokens([Some(11), Some(1967), Some(210770), Some(14704)]),
            Some(227452)
        );
        assert_eq!(tokens([None, Some(5), None, None]), Some(5));
        assert_eq!(tokens([None; 4]), None);
        assert_eq!(fmt_tokens(450), "450");
        assert_eq!(fmt_tokens(500), "0.5k");
        assert_eq!(fmt_tokens(1400), "1.4k");
        assert_eq!(fmt_tokens(1_200_000), "1.2M");
        assert_eq!(fmt_wall(143.0), "2:23");
    }

    #[test]
    fn cost_an_outcome_is_running_ok_lost_or_failed_with_its_reason() {
        assert_eq!(Outcome::of("running", None), Outcome::Running);
        assert_eq!(Outcome::of("succeeded", None), Outcome::Ok);
        assert_eq!(Outcome::of("failed", Some("lost")), Outcome::Lost);
        assert_eq!(
            Outcome::of("failed", Some("agent-error")).label(),
            "agent-error"
        );
        assert_eq!(Outcome::of("failed", None).label(), "failed");
    }

    #[test]
    fn cost_every_schema_kind_has_a_row_the_bug_lane_shares_one_and_an_unknown_kind_comes_last() {
        let mut i = demo::cost_input();
        i.kinds = vec![
            KindInput {
                step: "cut".into(),
                count: 2,
                tokens: 2000,
                pu: 0.13,
            },
            KindInput {
                step: "zeta".into(),
                count: 1,
                tokens: 10,
                pu: 0.01,
            },
        ];
        let v = build(i);
        let names: Vec<&str> = v.kinds.iter().map(|k| k.kind.as_str()).collect();
        assert_eq!(
            names,
            [
                "shape",
                "design",
                "cut",
                "check",
                "rebase",
                "fix · reproduce",
                "zeta"
            ]
        );
        assert_eq!((v.kinds[2].count, v.kinds[0].count), (2, 0));
    }

    #[test]
    fn cost_a_run_row_names_its_task_and_adds_its_tokens() {
        let mut i = demo::cost_input();
        let mut lost = run(28, "shape");
        lost.tokens_in = None;
        lost.tokens_out = None;
        lost.cache_read = None;
        lost.cache_write = None;
        lost.plan_usage = None;
        lost.status = "failed".into();
        lost.exit_reason = Some("lost".into());
        i.runs = vec![run(35, "cut"), lost];
        let v = build(i);
        assert_eq!(v.runs[0].task, "demo F30 percent discount line");
        assert_eq!(v.runs[0].tokens, Some(1400));
        assert_eq!(
            (v.runs[1].tokens, v.runs[1].outcome.clone()),
            (None, Outcome::Lost)
        );
    }

    #[test]
    fn cost_the_average_per_feature_needs_a_planned_feature() {
        let mut i = demo::cost_input();
        i.planned_features = 0;
        assert_eq!(build(i.clone()).per_feature, None);
        i.planned_features = 4;
        i.planned_pu = 0.84;
        let (avg, n) = build(i).per_feature.unwrap();
        assert_eq!(n, 4);
        assert!((avg - 0.21).abs() < 1e-9);
    }

    #[test]
    fn cost_the_line_says_runs_wait_with_the_free_time_when_held() {
        let w = |pct| PlanWindow::read(0.95, 2.5, pct, Some("16:00".into()));
        assert_eq!(
            line(0.95, 0.07, &w(38.0)),
            "cost  today 0.95 pu · $3.80   plan window 38 % (claude) · frees 16:00 · runs wait at 85 %   running now 0.07 pu   4 data ›"
        );
        let held = line(0.95, 0.0, &w(88.0));
        assert!(
            held.contains("plan window 88 % (claude) · runs wait, free 16:00"),
            "{held}"
        );
        assert!(!held.contains("wait at"), "{held}");
    }

    #[test]
    fn sys38_the_line_without_a_reading_shows_no_share_and_says_why() {
        let mut w = PlanWindow::unread(2.3, 2.5);
        assert!(line(0.0, 0.0, &w).contains("plan window not read   "));
        w.unread = Some("cannot run `claude`".into());
        let l = line(0.0, 0.0, &w);
        assert!(
            l.contains("unknown · runs wait, usage cannot be read: cannot run `claude`"),
            "{l}"
        );
        assert!(!l.contains('%'), "{l}");
    }

    #[test]
    fn real_usage_the_line_names_claude_as_the_source_with_the_reset_time() {
        let claude = |pct| PlanWindow::read(0.1, 2.5, pct, Some("16:00".into()));
        let l = line(0.95, 0.07, &claude(42.0));
        assert!(
            l.contains("plan window 42 % (claude) · frees 16:00 · runs wait at 85 %"),
            "{l}"
        );
        let held = line(0.95, 0.0, &claude(88.0));
        assert!(
            held.contains("plan window 88 % (claude) · runs wait, free 16:00"),
            "{held}"
        );
    }

    #[test]
    fn bug159_the_line_names_a_hit_usage_limit_with_and_without_a_reading() {
        let hold = |mut w: PlanWindow| {
            w.usage_limit = Some(b42_store::usage::LimitHold {
                agent: "claude".into(),
                until: "22:00".into(),
                reset_read: true,
            });
            w.frees_at = Some("22:00".into());
            w
        };
        let read = line(0.0, 0.0, &hold(PlanWindow::read(0.1, 2.5, 100.0, None)));
        assert!(
            read.contains("100 % (claude) · Claude usage limit hit · runs wait, free 22:00"),
            "{read}"
        );
        let mut w = hold(PlanWindow::unread(0.1, 2.5));
        w.unread = Some("cannot run `claude`".into());
        let unread = line(0.0, 0.0, &w);
        assert!(
            unread.contains(
                "Claude usage limit hit · runs wait, free 22:00 · usage cannot be read: cannot run"
            ),
            "{unread}"
        );
        assert!(!unread.contains('%') && !unread.contains("NaN"), "{unread}");
    }

    #[test]
    fn cost_keys_move_the_selection_scroll_the_handoff_and_quit() {
        let mut app = CostApp::new(demo::cost());
        app.key(Key::PageDown);
        assert_eq!(app.scroll, PAGE);
        app.key(Key::Down);
        assert_eq!((app.selected, app.scroll), (1, 0));
        for _ in 0..40 {
            app.key(Key::Down);
        }
        assert_eq!(app.selected, app.view.runs.len() - 1);
        app.key(Key::Up);
        assert_eq!(app.selected, app.view.runs.len() - 2);
        assert!(app.key(Key::Quit) && app.key(Key::Esc));
    }

    #[test]
    fn cost_a_reload_keeps_the_selection_on_the_same_run() {
        let mut app = CostApp::new(demo::cost());
        app.key(Key::Down);
        let id = app.current().unwrap().id;
        let mut v = demo::cost();
        v.runs.remove(0);
        app.set_data(v);
        assert_eq!(app.current().unwrap().id, id);
        app.set_data(CostView::default());
        assert!(app.current().is_none());
        app.key(Key::Down);
    }
}
