# Fix handoff, bug #387

## State

Before the scheduler starts or builds a `planned` or `building` feature, it
checks the rows (`rows_hold` in `crates/b42-feature/src/sched.rs`):

- `docs/features/<n>/feature.md` is on the default branch;
- every `satisfied` story has a succeeded Test run in `step_runs`, or the
  handoff its Test run left.

If either fails, the feature keeps its state, nothing of it starts, and one
Inbox item asks the owner. Its options are `accept` and `reset` (unrun
stories go back to `waiting`), or `accept` and `check again` when only the
spec is missing. Migration `0062` keeps the item and what was accepted.

How F367's rows were written: no lane writes them this way (see
`reproduce.md`). I did not see the live database.

The merge queue ended `Failed` on `ci / rust`, in `b42-acceptance::f234`.
**CI stays red until the fixture of `f234.rs` has a spec.** This retry changed
only this handoff.

- I reproduced it: `a_deploy_keeps_the_pause` and `resume` fail at
  `f234.rs:379`, the other two `f234` tests pass.
- The daemon does start. `started` in that assertion is the story's
  `started_at`: the story did not start.
- The cause is the spec check, not the migration. The test's feature is
  `planned` and its fake main is empty, so the fix holds it. With the check
  switched off for one run, all 4 `f234` tests passed; the check is back.
- I found no product change that fits both: `bug387.rs` requires such a
  feature to be held. I did not weaken or edit `f234`.

Run on this tree:

- `b42-feature` and `b42-store`: 567 passed, 1 skipped, both bug tests among
  them.
- `bug386` and `bug259` of `b42`: 4 passed.
- `f234`: 2 passed, 2 failed, as above.

I did not run the whole workspace or clippy in this retry.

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

All were given by Claude on the owner's behalf.

- Note on this retry: `ci / rust` fails only in `f234`; look at what this
  branch changes at daemon start, first the migration; do not weaken `f234`.
- Item 610: an Inbox item is required; keep both tests in `bug387.rs`; the
  feature stays in its state until the owner answers; fixtures in `sched.rs`
  may get a spec and a Test run, with no weaker assertions.
- Items 616 to 622: yes to fixture-only changes in `sched.rs`,
  `pause_sched.rs`, `question_story.rs`, `bug259.rs`, `f188.rs`, `f201.rs` and
  `gate.rs`; no assertion changes.
- Item 623: `accept` or `check again` is enough; build no reset that removes
  stories here.
- Item 658: yes to the spec fixture in `bug386.rs`, no assertion changes. The
  merge queue moves the migration to the next free number. The migration is a
  protected path, so the merge goes to the owner.

Inbox item 689:

```text
Question:
TEST CHANGE: crates/b42-acceptance/tests/f234.rs:237: put `docs/features/1/feature.md` on the fake main

Answer:
yes. Claude on the owner's behalf: a fixture change only. The fake main gets the spec that a planned feature needs now; every assertion of f234 stays.
```

## Next

`f234.rs` came to need the same fixture change as the others. The earlier
approvals name other files. The change gives the fake of `World::new` the spec
of its ready story's feature (issue 1); no assertion changes.

- QUESTION: TEST CHANGE: crates/b42-acceptance/tests/f234.rs:237: put
  `docs/features/1/feature.md` on the fake main
