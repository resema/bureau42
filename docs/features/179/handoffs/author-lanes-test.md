# Handoff: Test 179/author-lanes

## State

- 19 new tests, all failing:
  - `crates/b42-bug/tests/author.rs` (3): bureau42's `retry` reruns with its
    words when nothing else changed, the owner's `retry` note reaches the
    rerun, a send-back for both authors.
  - `crates/b42-feature/tests/author.rs` (7): the pack's file name for both
    authors and the marker, T1 send back, T1 approve note to Design, T2 send
    back, queue send back to Cut, feature `retry`, the `cut` item over a StR
    change.
  - `crates/b42-feature/tests/author_lanes.rs` (5): story send-back and
    `retry`, the Resolve retry for both authors, Accept send-back and `retry`.
  - `crates/b42-feature/tests/author_playbooks.rs` (2): "the note", and the
    `## Assumptions` rule in every playbook with a handoff.
  - `crates/b42-wire/tests/adapters.rs` (2 added): `DbInbox` hands note and
    author to the bug and feature lanes.
- Stubs, only added lines:
  - `crates/b42-bug/src/fakes.rs`: `Fake::answer_with_note` and
    `Fake::answer_as_bureau42`.
  - `crates/b42-feature/src/fakes.rs`: `FakeDesign::answer_as_bureau42`.
- Ran `cargo nextest run --profile ci` for `b42-bug`, `b42-feature`,
  `b42-wire`, `b42`, `b42-board`, `b42-acceptance`, `b42d` and `b42-queue`:
  1168 tests, 1149 passed, 19 failed, all of them new.
- Tests behind a stub were also run once with the stubs filled in as plain
  owner answers: they reach their assertions. The two control cases of the
  `cut` item test pass that way. The stubs are `todo!()` again.

## Assumptions

- ASSUMPTION: the fakes script bureau42's answer with the decision number, and
  only an unkept one. How `Answer` and the bug lane's port carry note and
  author is free; the tests name no new field.
- ASSUMPTION: a lane words bureau42 with exactly `author_words`, decision
  number included, and no longer writes "Owner's note" for it.
- ASSUMPTION: after a send-back from the queue, the owner's text stays `The
  owner sent the pull request back: <note>`. For bureau42 the queue's detail
  (words and note) is in the input and `The owner sent` is not.
- ASSUMPTION: "the note of a bug's retry" holds for the owner's note too; its
  wording in the rerun is free.
- ASSUMPTION: `cut`, `design` and the others get bureau42's note in
  `30-auto-note.md` when it came from T1, T2 or the queue.
- ASSUMPTION: the body of the raised `cut` item names `stakeholder`.
- ASSUMPTION: the lane may learn who approved T1 from the answer or from the
  database. The `cut` test provides both: the fake's answer, and the item's
  row with its `auto_decisions` record.
- ASSUMPTION: each playbook says the rule in one paragraph that holds
  `bureau42`, `` `## Assumptions` ``, `` `ASSUMPTION` `` and the words
  ``never under `## Owner answers` ``, in every section that names
  `{handoff}`.
- ASSUMPTION: `owner's notes` under `## Owner answers` stays; every other
  `owner's note` goes from shape, design, cut, rebase and resolve.
- ASSUMPTION: the resolve `retry` section keeps the sentence `Do not rewrite
  earlier commits`, by which the test knows the section.

## Owner answers

none

## Next

- `crates/b42-bug/tests/question.rs` implements `Inbox::answer` with
  `Option<String>`, and `question_story.rs` and `question_accept.rs` implement
  `FeatureInbox::answer` with `Option<Answer>`. Build may not change them, so
  keep those signatures working, for example with a further trait method that
  has a default.
- `crates/b42-feature/src/store.rs` and the migrations are outside this story,
  so `features` gets no new column for who approved T1. The record must outlive
  the ticks of Design and Cut.
- Not tested: a kept T1 approval before a StR change. ADR-0035 point 8 is about
  a change no owner saw, so a kept one should read as the owner's.
- Not tested: the bug lane's "you asked for a test" texts (exception body, pull
  request description, issue comment) after a send-back by bureau42. They say
  "you" or "the owner" today, and arc42 08 does not list them.
