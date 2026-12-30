//! F209 s1: the rule of what is accepted, with and without an adoption (ADR-0065).

use b42_bug::adoption::{Adoption, Change, IssueText, accepted};

const OWNER: &str = "owner";
const CREATED: &str = "2026-12-01T10:00:00Z";
const EARLIER: &str = "2026-12-02T10:00:00Z";
const ADOPTED: &str = "2026-12-03T10:00:00Z";
const LATER: &str = "2026-12-04T10:00:00Z";
const LATEST: &str = "2026-12-05T10:00:00Z";

fn issue(author: Option<&str>, changes: &[(&str, Option<&str>)]) -> IssueText {
    IssueText {
        title: "the title".into(),
        body: "the body".into(),
        author: author.map(Into::into),
        created_at: CREATED.into(),
        changes: changes
            .iter()
            .map(|(at, editor)| Change {
                at: (*at).into(),
                editor: editor.map(Into::into),
            })
            .collect(),
        complete: true,
    }
}

/// An adoption of the text [`issue`] has, taken when the newest change was at `changed_at`.
fn adoption(changed_at: &str) -> Adoption {
    Adoption {
        title: "the title".into(),
        body: "the body".into(),
        changed_at: changed_at.into(),
    }
}

/// An adoption at `changed_at` of another title and body than [`issue`] has.
fn adoption_of_other_text(changed_at: &str) -> Adoption {
    Adoption {
        title: "the old title".into(),
        body: "the old body".into(),
        changed_at: changed_at.into(),
    }
}

/// The answer, which must not depend on the order the changes are listed in.
fn answer(mut issue: IssueText, adoption: Option<&Adoption>) -> bool {
    let first = accepted(&issue, OWNER, adoption);
    issue.changes.reverse();
    assert_eq!(
        accepted(&issue, OWNER, adoption),
        first,
        "the order of the list changes the answer: {issue:?}"
    );
    first
}

#[test]
fn f209_without_an_adoption_the_owners_untouched_issue_is_accepted() {
    assert!(answer(issue(Some(OWNER), &[]), None));
}

#[test]
fn f209_without_an_adoption_the_owners_own_edits_are_accepted() {
    let edited = issue(Some(OWNER), &[(EARLIER, Some(OWNER)), (LATER, Some(OWNER))]);
    assert!(answer(edited, None));
}

#[test]
fn f209_the_owners_login_matches_in_any_case() {
    let edited = issue(Some("Owner"), &[(EARLIER, Some("OWNER"))]);
    assert!(answer(edited, None));
}

#[test]
fn f209_without_an_adoption_a_strangers_issue_is_not_accepted() {
    assert!(!answer(issue(Some("stranger"), &[]), None));
    let owner_edited = issue(Some("stranger"), &[(EARLIER, Some(OWNER))]);
    assert!(!answer(owner_edited, None));
}

#[test]
fn f209_without_an_adoption_an_issue_with_no_named_author_is_not_accepted() {
    assert!(!answer(issue(None, &[]), None));
    assert!(!answer(issue(None, &[(EARLIER, Some(OWNER))]), None));
}

#[test]
fn f209_without_an_adoption_a_change_by_someone_else_is_not_accepted_in_any_order() {
    let stranger = Some("stranger");
    let owner = Some(OWNER);
    for changes in [
        vec![(EARLIER, stranger)],
        vec![(EARLIER, stranger), (LATER, owner)],
        vec![(EARLIER, owner), (LATER, stranger)],
        vec![(EARLIER, owner), (ADOPTED, stranger), (LATER, owner)],
    ] {
        assert!(!answer(issue(Some(OWNER), &changes), None), "{changes:?}");
    }
}

#[test]
fn f209_without_an_adoption_a_change_with_no_named_editor_is_not_accepted() {
    assert!(!answer(issue(Some(OWNER), &[(EARLIER, None)]), None));
}

#[test]
fn f209_without_an_adoption_an_incomplete_history_is_not_accepted() {
    let mut cut = issue(Some(OWNER), &[]);
    cut.complete = false;
    assert!(!answer(cut, None));
}

#[test]
fn f209_an_adopted_strangers_issue_is_accepted() {
    let untouched = issue(Some("stranger"), &[]);
    assert!(answer(untouched, Some(&adoption(CREATED))));
    let deleted_account = issue(None, &[]);
    assert!(answer(deleted_account, Some(&adoption(CREATED))));
}

#[test]
fn f209_changes_before_the_adoption_do_not_count_against_it() {
    for editor in [Some("stranger"), Some(OWNER), None] {
        let edited = issue(Some("stranger"), &[(EARLIER, editor)]);
        assert!(answer(edited, Some(&adoption(ADOPTED))), "{editor:?}");
    }
}

#[test]
fn f209_an_adopted_issue_of_the_owner_that_someone_else_edited_is_accepted() {
    let edited = issue(Some(OWNER), &[(EARLIER, Some("stranger"))]);
    assert!(answer(edited, Some(&adoption(EARLIER))));
}

#[test]
fn f209_a_later_change_by_the_author_or_an_unnamed_editor_ends_the_adoption() {
    for editor in [Some("stranger"), Some("third"), None] {
        let edited = issue(Some("stranger"), &[(LATER, editor)]);
        // The stored text differs, as after a real change; then equal, as after a change undone.
        assert!(!answer(
            edited.clone(),
            Some(&adoption_of_other_text(ADOPTED))
        ));
        assert!(!answer(edited, Some(&adoption(ADOPTED))), "{editor:?}");
    }
}

#[test]
fn f209_a_change_undone_still_ends_the_adoption() {
    // Changed and changed back: title and body equal the adopted ones again.
    let undone = issue(
        Some("stranger"),
        &[(LATER, Some("stranger")), (LATEST, Some("stranger"))],
    );
    assert!(!answer(undone, Some(&adoption(ADOPTED))));
    let undone_by_owner = issue(
        Some("stranger"),
        &[(LATER, Some("stranger")), (LATEST, Some(OWNER))],
    );
    assert!(!answer(undone_by_owner, Some(&adoption(ADOPTED))));
}

#[test]
fn f209_after_the_adoption_no_order_with_a_strangers_change_is_accepted() {
    let stranger = Some("stranger");
    let owner = Some(OWNER);
    for changes in [
        vec![(LATER, stranger), (LATEST, owner)],
        vec![(LATER, owner), (LATEST, stranger)],
        vec![(EARLIER, owner), (LATER, stranger)],
    ] {
        let edited = issue(Some("stranger"), &changes);
        assert!(
            !answer(edited, Some(&adoption_of_other_text(ADOPTED))),
            "{changes:?}"
        );
    }
}

#[test]
fn f209_a_later_edit_by_the_owner_keeps_the_adoption() {
    for changes in [
        vec![(LATER, Some(OWNER))],
        vec![(EARLIER, Some("stranger")), (LATER, Some(OWNER))],
        vec![(LATER, Some("OWNER")), (LATEST, Some(OWNER))],
    ] {
        let edited = issue(Some("stranger"), &changes);
        assert!(
            answer(edited, Some(&adoption_of_other_text(ADOPTED))),
            "{changes:?}"
        );
    }
}

#[test]
fn f209_with_no_later_change_the_text_must_equal_the_adopted_one() {
    let current = issue(Some("stranger"), &[(EARLIER, Some("stranger"))]);
    let other_title = Adoption {
        title: "the old title".into(),
        ..adoption(ADOPTED)
    };
    let other_body = Adoption {
        body: "the old body".into(),
        ..adoption(ADOPTED)
    };
    assert!(!answer(current.clone(), Some(&other_title)));
    assert!(!answer(current, Some(&other_body)));
}

#[test]
fn f209_a_change_in_the_same_second_as_the_adoption_passes_only_with_the_adopted_text() {
    for editor in [Some("stranger"), Some(OWNER), None] {
        let same_second = issue(Some("stranger"), &[(ADOPTED, editor)]);
        assert!(
            answer(same_second.clone(), Some(&adoption(ADOPTED))),
            "{editor:?}"
        );
        // Not later than the adoption, so not an edit of the owner's after it either.
        assert!(
            !answer(same_second, Some(&adoption_of_other_text(ADOPTED))),
            "{editor:?}"
        );
    }
}

#[test]
fn f209_an_incomplete_history_is_not_accepted_with_an_adoption() {
    let mut cut = issue(Some(OWNER), &[(LATER, Some(OWNER))]);
    cut.complete = false;
    assert!(!answer(cut, Some(&adoption(ADOPTED))));
}
