# Handoff: Test 179/author-feature

## State

- 10 tests, written to fail until Build:
  - `crates/b42-feature/tests/author.rs` (5): T1 send back, T1 approve note to
    Design, send-back of the cut (at T2 and from the queue), feature `retry`,
    the `cut` item over a StR change. Each note test covers both authors.
  - `crates/b42-feature/tests/author_lanes.rs` (5): story send-back and
    `retry`, the Resolve retry for both authors, Accept send-back and `retry`.
- Both files start from commit b6d6ec1. Changes to it:
  - The pack marker test and the queue send-back test pass on today's code, so
    their checks moved into the T1 and T2 send-back tests.
  - The owner's half was added to the note tests of the feature lane.
  - "Not bureau42" is checked by bureau42's words with the decision number, so
    that `author-playbooks` may name bureau42 in a playbook.
  - `author_playbooks.rs` is left to story `author-playbooks`.
- Stub, only added lines: `crates/b42-feature/src/fakes.rs`,
  `FakeDesign::answer_as_bureau42`.

## Assumptions

- ASSUMPTION: the fake scripts bureau42's answer with the decision number, and
  only an unkept one. How `Answer` carries the author is free; the tests name
  no new field.
- ASSUMPTION: a lane words bureau42 with exactly `author_words`, decision
  number included, and no longer writes "Owner's note" for it.
- ASSUMPTION: after a send-back from the queue, the owner's text stays `The
  owner sent the pull request back: <note>`. For bureau42 the queue's detail
  (words and note) is in the input and `The owner sent` is not.
- ASSUMPTION: the body of the raised `cut` item names `stakeholder`.
- ASSUMPTION: the lane may learn who approved T1 from the answer or from the
  database. The `cut` test provides both: the fake's answer, and the item's row
  with its `auto_decisions` record.
- ASSUMPTION: the resolve `retry` section keeps the sentence `Do not rewrite
  earlier commits`, by which the test knows the section.
- ASSUMPTION: no scenario of the feature's acceptance demo is made to pass by
  this story alone, so there is no test under `crates/b42-acceptance`.

## Owner answers

- Owner, 2026-12-31 (story text): the Test step starts from `author.rs` and
  `author_lanes.rs` of commit b6d6ec1.

Inbox item 600:

```text
Question:
`DbInbox` in `crates/b42-wire/src/inbox.rs` is outside this story's paths, but it builds `b42_feature::Answer` and passes no author on. It only puts bureau42's words in front of a non-empty note. So in the daemon a `retry` without a note does not name bureau42, and one with a note reads "Owner's note:" above the words unless the lane reads them from the note. May this story change that file too?

Answer:
Claude on the owner's behalf: yes. This story may change crates/b42-wire/src/inbox.rs as far as needed to pass the author (owner or bureau42) on in b42_feature::Answer, so a retry without a note still names bureau42 and a note by bureau42 never reads as the owner's. Change nothing else in that file. Keep FeatureInbox::answer returning Option<Answer> working for question_story.rs, question_accept.rs and question_feature.rs.
```

## Next

- QUESTION: `DbInbox` in `crates/b42-wire/src/inbox.rs` is outside this story's
  paths, but it builds `b42_feature::Answer` and passes no author on. It only
  puts bureau42's words in front of a non-empty note. So in the daemon a
  `retry` without a note does not name bureau42, and one with a note reads
  "Owner's note:" above the words unless the lane reads them from the note. May
  this story change that file too?
- While `inbox.rs` stays as it is, a new field on `Answer` breaks its build. A
  further `FeatureInbox` method with a default keeps it compiling, but then the
  prefix is all the lane gets from `DbInbox`.
- `question_story.rs`, `question_accept.rs` and `question_feature.rs` implement
  `FeatureInbox::answer` with `Option<Answer>`. Keep that signature working.
- `store.rs` and the migrations are outside this story, so `features` gets no
  column for who approved T1. The record must outlive the ticks of Design and
  Cut.
- Not tested: a kept T1 approval before a StR change. ADR-0035 point 8 is about
  a change no owner saw, so a kept one should read as the owner's.
