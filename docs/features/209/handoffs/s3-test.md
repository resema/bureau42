# Handoff: Test 209/s3

## State

- PR #207 is on the default branch: the author check and the "left alone"
  item sit in the listing behind `open_bugs` and `open_features`. The tests
  build on it, as the spec says.
- New tests: `crates/b42-wire/tests/adoption.rs` (13, among them the monitor
  and Accept scenarios) and `crates/b42-bug/tests/intake_bugs.rs` (1).
- The monitor and Accept tests are in `b42-wire`, because `b42-feature` has no
  way to use the real GitHub adapter without a manifest change.
- Changed tests: the eight listed in the story, in `forge.rs`, `outsiders.rs`
  and `bug210.rs`. Every case they checked is now checked against
  `intake_bugs`, or for features against `open_features`.
- Added `issue_answer` and `FakeGh::build_by_number` to
  `crates/b42-wire/tests/common/mod.rs`.
- Added only `intake_bugs` to the fake forges in `first_lane.rs`,
  `question_withdraw.rs` and `crates/b42-feature/tests/bug319.rs`.
- Stubs, each `intake_bugs`: the trait signature in
  `crates/b42-bug/src/ports.rs`, and `todo!()` bodies in
  `crates/b42-bug/src/fakes.rs` and `crates/b42-wire/src/github.rs`.
- Tests of `b42-bug`, `b42`, `b42-board`, `b42-acceptance`, `b42-feature`,
  `b42-wire`, `b42d` and `b42-queue`: 1302 run, 1280 passed. The 22 that fail
  are the 14 new ones and the 8 changed ones.

## Assumptions

- ASSUMPTION: each issue is read with `b42_gh::issue::read`, whose call ends
  in `number=<n>`. The fake `gh` picks its answer by that.
- ASSUMPTION: intake still lists with
  `issues?labels=<label>&state=open&per_page=100`.
- ASSUMPTION: an issue listed without `node_id` is still not accepted (#210,
  "a field GitHub leaves out"), although the read goes by number. The owner
  asked that no case be dropped.
- ASSUMPTION: `intake_bugs` returns an error that names the HTTP status when
  a read fails, as the #210 test asked of the listing. The new failed-read
  test accepts an error or a skipped issue.
- ASSUMPTION: a partial history raises the item, as a change by someone else
  does (ADR-0065 decision 5).
- ASSUMPTION: the item about recorded work holds the words `recorded text`.
- ASSUMPTION: the item holds `b42 adopt <n>`, and `--repo o/r` when two
  repositories are registered. It has the options `ok` and `adopted` and
  names both in its body (s1 handoff, SYS-30).
- ASSUMPTION: intake closes the item with the answer `adopted`, answered by
  `bureau42`.

## Owner answers

- Inbox item 542: no default body for `intake_bugs`; add only the fake's
  `intake_bugs` to the three further test files.
- Inbox item 543: change the listed tests to check `intake_bugs` and the new
  calls, and drop no case.

## Next

- `bug183_the_owner_is_told_once_of_each_issue_left_alone`, a unit test
  inside `crates/b42-wire/src/github.rs`, expects `open_bugs` to filter and to
  raise items. It contradicts the spec and the story does not list it. It has
  to move to `intake_bugs`, with reads in the shape of s2.
- `Fake::intake_bugs` needs a real body: the lane tests use it once the lane's
  intake calls `intake_bugs`.
- The old edits query (`EDITS_QUERY`, `edited_by_others`) has unit tests in
  `github.rs`. Intake now takes the rule of s1, so they may go with it.
- `follow_edit` in `b42-feature` still takes over the owner's later edits of a
  feature not yet shaped. No new test asserts anything about that.
- The s2 query has not been run against real GitHub (s2 handoff). Intake
  relies on it from this story on.
