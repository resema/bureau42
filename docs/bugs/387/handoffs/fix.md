# Fix handoff, bug #387

## State

Before the scheduler starts or builds a `planned` or `building` feature, it now
checks the rows (`rows_hold` in `crates/b42-feature/src/sched.rs`):

- `docs/features/<n>/feature.md` is on the default branch;
- every `satisfied` story has a succeeded Test run in `step_runs`, or the
  handoff its Test run left.

If either fails, the feature keeps its state, nothing of it starts, and one
Inbox item asks the owner. Its options are `accept` and `reset` (unrun
stories go back to `waiting`), or `accept` and `check again` when only the
spec is missing. Migration `0059` keeps the item and what was accepted. The
item shows the feature's reference, and `b42 demo reset` removes it.

How F367's rows were written: no lane writes them this way (see
`reproduce.md`). I did not see the live database.

Tests, on the final code: both bug tests pass. `cargo fmt --check` is clean,
and so is clippy on `b42-feature`, `b42-store` and `b42`.

I ran the 14 crates that are changed or depend on a changed one: 1886 tests,
1837 passed, 49 failed, 4 skipped. **CI will be red until the fixtures below
change.** With the spec check switched off for a moment:

- in `b42-feature`, only the spec bug test and the two `satisfied` tests of
  `sched.rs` failed;
- the files with the other 6 failures (`bug259`, `f188`, `f201`, `gate`) all
  passed.

So the failures outside those two `satisfied` tests come from fixtures with no
spec on main.

## Assumptions

- ASSUMPTION: the handoff a Test run left (`handoff_step = 'test'`) counts as
  proof of a run, beside a `step_runs` row. The fake runner of the tests writes
  no `step_runs` row.
- ASSUMPTION: a hand edit of a story that already had a Test run is not caught.
- ASSUMPTION: the option names `accept`, `reset` and `check again`.
- ASSUMPTION: `accept` is allowed for a missing spec too, so the owner can let a
  feature run without one.
- ASSUMPTION: the feature waits for the answer, even if the spec lands on main
  in the meantime.
- ASSUMPTION: a feature already `built` or later is not checked.

## Owner answers

Inbox item 610 (answered by Claude on the owner's behalf): an Inbox item is
required; keep both tests in `bug387.rs`; the feature stays in its state until
the owner answers; changes in `sched.rs` are fine where the fixture lacks a
spec or sets `satisfied` without a `step_runs` row, without weaker assertions.

Inbox item 616:

```text
Question:
TEST CHANGE: crates/b42-feature/tests/sched.rs:143: put `docs/features/3/feature.md` (and `4` for `add_feature`) on the fake main; at lines 562 and 584 add a succeeded `test` row in `step_runs` for each story set `satisfied`

Answer:
yes. Claude on the owner's behalf: approved as asked. Fixture only (spec file on the fake main; a succeeded test row in step_runs for each story set satisfied); no assertion changes or weakens.
```

Inbox item 617:

```text
Question:
TEST CHANGE: crates/b42-feature/tests/pause_sched.rs:92: put the specs of its features on the fake main

Answer:
yes. Claude on the owner's behalf: approved as asked. Fixture only (spec file on the fake main; a succeeded test row in step_runs for each story set satisfied); no assertion changes or weakens.
```

Inbox item 618:

```text
Question:
TEST CHANGE: crates/b42-feature/tests/question_story.rs:102: put `docs/features/3/feature.md` on the fake main

Answer:
yes. Claude on the owner's behalf: approved as asked. Fixture only (spec file on the fake main; a succeeded test row in step_runs for each story set satisfied); no assertion changes or weakens.
```

Inbox item 619:

```text
Question:
TEST CHANGE: crates/b42/tests/bug259.rs:71: put `docs/features/3/feature.md` on the fake main

Answer:
yes. Claude on the owner's behalf: approved as asked. Fixture only (spec file on the fake main; a succeeded test row in step_runs for each story set satisfied); no assertion changes or weakens.
```

Inbox item 620:

```text
Question:
TEST CHANGE: crates/b42-acceptance/tests/f188.rs:383: put `docs/features/10/feature.md` on the fake main

Answer:
yes. Claude on the owner's behalf: approved as asked. Fixture only (spec file on the fake main; a succeeded test row in step_runs for each story set satisfied); no assertion changes or weakens.
```

Inbox item 621:

```text
Question:
TEST CHANGE: crates/b42-acceptance/tests/f201.rs:69: put `docs/features/5/feature.md` on the fake main

Answer:
yes. Claude on the owner's behalf: approved as asked. Fixture only (spec file on the fake main; a succeeded test row in step_runs for each story set satisfied); no assertion changes or weakens.
```

Inbox item 622:

```text
Question:
TEST CHANGE: crates/b42-wire/tests/gate.rs:250: put `docs/features/3/feature.md` on the fake main

Answer:
yes. Claude on the owner's behalf: approved as asked. Fixture only (spec file on the fake main; a succeeded test row in step_runs for each story set satisfied); no assertion changes or weakens.
```

Inbox item 623:

```text
Question:
For a missing spec the item cannot reset the feature to `idea`, as was done by hand for F367. Is `accept` or `check again` enough, or should a `reset` be built that removes the stories and shapes the feature again?

Answer:
Claude on the owner's behalf: accept or check again is enough for this bug. Do not build a reset that removes stories and shapes the feature again here; that is a feature of its own and will be raised as one. Until then a feature without its spec waits on the owner's item, and the owner resets it by hand if needed, as for F367.
```

## Next

I changed no test file. Item 610 already approves the `sched.rs` change; the
other six files are not covered by it. No assertion needs to change.

- QUESTION: TEST CHANGE: crates/b42-feature/tests/sched.rs:143: put
  `docs/features/3/feature.md` (and `4` for `add_feature`) on the fake main;
  at lines 562 and 584 add a succeeded `test` row in `step_runs` for each story
  set `satisfied`
- QUESTION: TEST CHANGE: crates/b42-feature/tests/pause_sched.rs:92: put the
  specs of its features on the fake main
- QUESTION: TEST CHANGE: crates/b42-feature/tests/question_story.rs:102: put
  `docs/features/3/feature.md` on the fake main
- QUESTION: TEST CHANGE: crates/b42/tests/bug259.rs:71: put
  `docs/features/3/feature.md` on the fake main
- QUESTION: TEST CHANGE: crates/b42-acceptance/tests/f188.rs:383: put
  `docs/features/10/feature.md` on the fake main
- QUESTION: TEST CHANGE: crates/b42-acceptance/tests/f201.rs:69: put
  `docs/features/5/feature.md` on the fake main
- QUESTION: TEST CHANGE: crates/b42-wire/tests/gate.rs:250: put
  `docs/features/3/feature.md` on the fake main
- QUESTION: For a missing spec the item cannot reset the feature to `idea`, as
  was done by hand for F367. Is `accept` or `check again` enough, or should a
  `reset` be built that removes the stories and shapes the feature again?
