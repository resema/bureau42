//! The steps panel's data: both lanes, one line per step, and the one
//! function that maps a feature or bug state to a step.
//!
//! ## The mapping
//!
//! Feature lane: `idea`, `shape`, `T1`, `design`, `cut`, `T2`, `planned`, `building`, `built`.
//!
//! | Feature state | Step | Note |
//! | --- | --- | --- |
//! | `idea`, no running Shape run | `idea` | waits for Shape |
//! | `idea`, a Shape run is running | `shape` | |
//! | `shaped` | `T1` | the intent waits for the owner |
//! | `intent-ok` | `design` | Design runs next or now |
//! | `designed` | `cut` | Cut runs next or now (`ASSUMPTION`: F5 is not on `main`) |
//! | `cut` | `T2` | the stories wait for the owner |
//! | `cut-ok` | `planned` | `ASSUMPTION`: the stories load next, so it counts as planned |
//! | `planned` | `planned` | |
//! | `building` | `building` | G3: stories are being built |
//! | `built` | `built` | G3: every story shipped, `main` green |
//! | `exception` | the step of its `resume_state` | an item holds it, so the step lights up |
//! | `dropped` | none | not shown |
//!
//! Bug lane: `intake`, `reproduce`, `fix`, `CI`, `queue`, `shipped`.
//!
//! | Bug state | Step | Note |
//! | --- | --- | --- |
//! | `recorded` | `intake` | waits for Reproduce |
//! | `reproducing` | `reproduce` | `ASSUMPTION`: the wait for the red CI counts here |
//! | `red` | `fix` | the failing test is confirmed; Fix runs next |
//! | `fixing`, a Fix run is running | `fix` | |
//! | `fixing`, no Fix run | `CI` | the fix is pushed, CI decides (`ASSUMPTION`) |
//! | `green` | `queue` | `ASSUMPTION`: CI is green, the PR is opened and queued next |
//! | `queued` | `queue` | |
//! | `done` | `shipped` | only today's are shown (`ASSUMPTION`, keeps the lane short) |
//! | `exception` | the step of its `resume_state`, `intake` if it has none | `ASSUMPTION` |

use b42_bug::store::State as BugState;
use b42_feature::state::State as FeatureState;

/// Both lanes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StepsView {
    pub features: Vec<StepLine>,
    pub bugs: Vec<StepLine>,
}

/// One step: its label, and the items that sit at it.
#[derive(Debug, Clone, PartialEq)]
pub struct StepLine {
    pub label: &'static str,
    /// T1 and T2, the owner's touches.
    pub touch: bool,
    pub items: Vec<StepItem>,
}

impl StepLine {
    /// A step holding an item that needs the owner is lit.
    pub fn needs_you(&self) -> bool {
        self.items.iter().any(|i| i.needs_you)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepItem {
    pub reference: String,
    pub needs_you: bool,
}

pub const FEATURE_STEPS: [&str; 9] = [
    "idea", "shape", "T1", "design", "cut", "T2", "planned", "building", "built",
];
pub const BUG_STEPS: [&str; 6] = ["intake", "reproduce", "fix", "CI", "queue", "shipped"];

/// A feature as the lane view needs it.
#[derive(Debug, Clone)]
pub struct FeatureRow {
    pub reference: String,
    pub state: String,
    pub resume_state: Option<String>,
    /// A Shape run of this feature has status `running`.
    pub shape_running: bool,
    /// Its inbox item is open.
    pub needs_you: bool,
}

/// A bug as the lane view needs it.
#[derive(Debug, Clone)]
pub struct BugRow {
    pub reference: String,
    pub state: String,
    pub resume_state: Option<String>,
    /// A Fix run of this bug has status `running`.
    pub fix_running: bool,
    pub needs_you: bool,
}

/// The feature step for a state; `None` for `dropped`.
pub fn feature_step(
    state: FeatureState,
    resume: Option<FeatureState>,
    shape_running: bool,
) -> Option<&'static str> {
    Some(match state {
        FeatureState::Idea if shape_running => "shape",
        FeatureState::Idea => "idea",
        FeatureState::Shaped => "T1",
        FeatureState::IntentOk => "design",
        FeatureState::Designed => "cut",
        FeatureState::Cut => "T2",
        FeatureState::CutOk | FeatureState::Planned => "planned",
        FeatureState::Building => "building",
        // G4 B1: `accepted` shows as the last step; the Accept step has no column yet (B2).
        FeatureState::Built | FeatureState::Accepted => "built",
        FeatureState::Exception => {
            return match resume {
                // An exception never resumes into `exception`; guard the loop.
                Some(FeatureState::Exception) | None => Some("idea"),
                Some(r) => feature_step(r, None, false),
            };
        }
        FeatureState::Dropped => return None,
    })
}

/// The bug step for a state.
pub fn bug_step(state: BugState, resume: Option<BugState>, fix_running: bool) -> &'static str {
    match state {
        BugState::Recorded => "intake",
        BugState::Reproducing => "reproduce",
        BugState::Red => "fix",
        BugState::Fixing if fix_running => "fix",
        BugState::Fixing => "CI",
        BugState::Green | BugState::Queued => "queue",
        BugState::Done => "shipped",
        BugState::Exception => match resume {
            Some(BugState::Exception) | None => "intake",
            Some(r) => bug_step(r, None, false),
        },
    }
}

fn lane(labels: &[&'static str], placed: Vec<(&'static str, StepItem)>) -> Vec<StepLine> {
    labels
        .iter()
        .map(|&label| StepLine {
            label,
            touch: label == "T1" || label == "T2",
            items: placed
                .iter()
                .filter(|(step, _)| *step == label)
                .map(|(_, i)| i.clone())
                .collect(),
        })
        .collect()
}

/// Place features and bugs on their steps. A row with an unknown state is
/// skipped (the database check keeps those out).
pub fn build(features: &[FeatureRow], bugs: &[BugRow]) -> StepsView {
    let mut f = Vec::new();
    for r in features {
        let Ok(state) = FeatureState::parse(&r.state) else {
            continue;
        };
        let resume = r
            .resume_state
            .as_deref()
            .and_then(|s| FeatureState::parse(s).ok());
        if let Some(step) = feature_step(state, resume, r.shape_running) {
            f.push((
                step,
                StepItem {
                    reference: r.reference.clone(),
                    needs_you: r.needs_you,
                },
            ));
        }
    }
    let mut b = Vec::new();
    for r in bugs {
        let Ok(state) = BugState::parse(&r.state) else {
            continue;
        };
        let resume = r
            .resume_state
            .as_deref()
            .and_then(|s| BugState::parse(s).ok());
        b.push((
            bug_step(state, resume, r.fix_running),
            StepItem {
                reference: r.reference.clone(),
                needs_you: r.needs_you,
            },
        ));
    }
    StepsView {
        features: lane(&FEATURE_STEPS, f),
        bugs: lane(&BUG_STEPS, b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn every_feature_state_maps_to_a_step_of_the_lane() {
        let mut seen = Vec::new();
        for s in FeatureState::ALL {
            match feature_step(s, Some(FeatureState::Designed), false) {
                Some(step) => {
                    assert!(FEATURE_STEPS.contains(&step), "{s:?} -> {step}");
                    seen.push((s, step));
                }
                None => assert_eq!(s, FeatureState::Dropped),
            }
        }
        use FeatureState::*;
        assert_eq!(
            seen,
            vec![
                (Idea, "idea"),
                (Shaped, "T1"),
                (IntentOk, "design"),
                (Designed, "cut"),
                (Cut, "T2"),
                (CutOk, "planned"),
                (Planned, "planned"),
                (Building, "building"),
                (Built, "built"),
                (Accepted, "built"),
                (Exception, "cut"),
            ]
        );
    }

    #[test]
    fn a_running_shape_moves_an_idea_to_shape() {
        assert_eq!(feature_step(FeatureState::Idea, None, true), Some("shape"));
        assert_eq!(feature_step(FeatureState::Idea, None, false), Some("idea"));
    }

    #[test]
    fn a_feature_exception_sits_where_it_was_raised() {
        let e = FeatureState::Exception;
        assert_eq!(
            feature_step(e, Some(FeatureState::Shaped), false),
            Some("T1")
        );
        assert_eq!(
            feature_step(e, Some(FeatureState::Idea), true),
            Some("idea")
        );
        assert_eq!(feature_step(e, None, false), Some("idea"));
        assert_eq!(feature_step(e, Some(e), false), Some("idea"));
    }

    #[test]
    fn every_bug_state_maps_to_a_step_of_the_lane() {
        use BugState::*;
        let got: Vec<_> = [
            Recorded,
            Reproducing,
            Red,
            Fixing,
            Green,
            Queued,
            Done,
            Exception,
        ]
        .into_iter()
        .map(|s| bug_step(s, Some(Red), false))
        .collect();
        assert_eq!(
            got,
            [
                "intake",
                "reproduce",
                "fix",
                "CI",
                "queue",
                "queue",
                "shipped",
                "fix"
            ]
        );
        for s in got {
            assert!(BUG_STEPS.contains(&s));
        }
    }

    #[test]
    fn a_running_fix_keeps_a_fixing_bug_at_fix() {
        assert_eq!(bug_step(BugState::Fixing, None, true), "fix");
        assert_eq!(bug_step(BugState::Fixing, None, false), "CI");
        assert_eq!(bug_step(BugState::Exception, None, false), "intake");
        assert_eq!(
            bug_step(BugState::Exception, Some(BugState::Recorded), false),
            "intake"
        );
    }

    fn feature(r: &str, state: &str, needs: bool) -> FeatureRow {
        FeatureRow {
            reference: r.into(),
            state: state.into(),
            resume_state: None,
            shape_running: false,
            needs_you: needs,
        }
    }

    #[test]
    fn build_places_items_marks_touches_and_lights_needs_you() {
        let v = build(
            &[
                feature("demo F21", "shaped", true),
                feature("demo F20", "planned", false),
                feature("demo#9", "dropped", false),
                feature("demo#8", "bogus", false),
            ],
            &[BugRow {
                reference: "demo#16".into(),
                state: "exception".into(),
                resume_state: Some("red".into()),
                fix_running: false,
                needs_you: true,
            }],
        );
        let labels: Vec<_> = v.features.iter().map(|s| s.label).collect();
        assert_eq!(labels, FEATURE_STEPS);
        let t1 = &v.features[2];
        assert!(t1.touch && t1.needs_you());
        assert_eq!(t1.items[0].reference, "demo F21");
        assert!(v.features[5].touch && v.features[5].items.is_empty());
        assert!(!v.features[0].touch);
        let planned = &v.features[6];
        assert_eq!(planned.items.len(), 1);
        assert!(!planned.needs_you());
        let fix = &v.bugs[2];
        assert_eq!(fix.items[0].reference, "demo#16");
        assert!(fix.needs_you());
        let total: usize = v.features.iter().map(|s| s.items.len()).sum();
        assert_eq!(total, 2, "dropped and unknown states are not shown");
    }

    #[test]
    fn demo_lanes_match_the_click_dummy() {
        let v = demo::steps();
        let refs = |lane: &[StepLine], label: &str| -> Vec<String> {
            lane.iter()
                .find(|s| s.label == label)
                .unwrap()
                .items
                .iter()
                .map(|i| i.reference.clone())
                .collect()
        };
        assert_eq!(refs(&v.features, "T1"), ["demo F21"]);
        assert_eq!(refs(&v.bugs, "fix"), ["demo#17", "demo#16"]);
        assert_eq!(refs(&v.bugs, "shipped"), ["demo#10", "demo#12", "demo#14"]);
    }
}
