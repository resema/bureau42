//! F179 story `undo-question`: an undo opens an answered question again in its document.

use b42_inbox::decision::{decide, decide_as, parse, reopen};

const DOC: &str = "# Design\n\n### Q1: Are runs interactive? Decided: A\n\n\
| Option | Means |\n| --- | --- |\n| **A. Interactive (decided)** | Yes |\n| B. Read-only | No |\n\n\
Owner's note (2026-12-20): as in v1\n\n\
### Q2: May the board chat act?\n\nThe chat pane may do things for you.\n\n\
| Option | Means |\n| --- | --- |\n\
| A. Explain only | It reads state |\n\
| **B. Act on your yes** | It acts after you say yes |\n\
| C. Act freely | It answers itself |\n\n\
ASSUMPTION: the chat stays local.\n\n\
### Q3: When does the plan tab come?\n\n\
| Option | Means |\n| --- | --- |\n| A. G4 | Later |\n| B. G2 | Sooner |\n";

const BY: &str = "bureau42 in auto mode, unconfirmed (ASSUMPTION), decision 4";
const DAY: &str = "2026-12-28";

#[test]
fn undo_reopens_a_question_answered_against_the_recommendation_as_it_was() {
    let answered = decide_as(DOC, "Q2", "A", Some("read-only first"), DAY, Some(BY)).unwrap();
    let opened = reopen(&answered, "Q2", Some("B")).unwrap();
    assert_eq!(opened, DOC);
    assert!(parse(&opened)[1].is_open());
}

#[test]
fn undo_keeps_the_recommended_row_bold_when_it_was_the_answer() {
    let answered = decide_as(DOC, "Q2", "B", None, DAY, Some(BY)).unwrap();
    assert_eq!(reopen(&answered, "Q2", Some("B")).unwrap(), DOC);
}

#[test]
fn undo_leaves_no_bold_row_in_a_question_without_a_recommendation() {
    let answered = decide_as(DOC, "Q3", "A", Some("later"), DAY, Some(BY)).unwrap();
    assert_eq!(reopen(&answered, "Q3", None).unwrap(), DOC);
}

#[test]
fn undo_removes_the_note_line_of_an_answer_worded_as_the_owners() {
    let answered = decide(DOC, "Q2", "C", Some("go"), DAY).unwrap();
    assert_eq!(reopen(&answered, "Q2", Some("B")).unwrap(), DOC);
}
