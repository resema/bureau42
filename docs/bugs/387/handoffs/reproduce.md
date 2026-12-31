# Reproduce handoff, bug #387

## State

I added two failing tests in `crates/b42-feature/tests/bug387.rs` and fixed
nothing. Both drive the scheduler with stories written as the issue found them.

- `bug387_satisfied_stories_that_no_step_ran_do_not_build_the_feature`: the
  spec is on main, all three stories are `satisfied`, `step_runs` is empty. The
  feature still becomes `built`.
- `bug387_a_feature_without_its_spec_on_main_does_not_reach_building`: a
  `planned` feature has no spec on main. It still becomes `building`.

Both tests also expect an Inbox item. They fail today on the state assertion,
so the Inbox and story-tick assertions after it have not been reached.

I ran the tests of `b42-feature`: 362 run, 360 passed, only these two failed.
`cargo fmt --all --check` and clippy on the tests of `b42-feature` are clean.
I changed only a test file, so no dependent crate is affected.

Which path set the stories `satisfied`, from reading the code:

- No step run: the only code that writes `satisfied` is `StoryLane::satisfied`
  (`crates/b42-feature/src/story.rs`). It follows a Test run and saves a
  handoff in the same transaction. F367's stories had no handoff.
- Not the scheduler: it sets `started_at` before a story's first run, and F367
  had none. Its only other state writes are `ready` and `dropped`.
- Not an Inbox answer: no answer writes `satisfied`. `go on without` writes
  `dropped`.
- `planned` is set in code only by `merge_plan` (`cut.rs`), after the plan
  pull request is merged. The issue says no spec PR exists.

The scheduler trusts the rows: `StoryRow::done` accepts any `satisfied` story,
and nothing in `sched.rs` reads the spec. The Test step also runs when
`feature.md` is missing (it reads it as optional, `story.rs`).

## Assumptions

- ASSUMPTION: the rows were written outside bureau42's lanes, by hand or by
  another program with database access. I saw neither the live database nor
  the rows kept outside git, and I searched only the current code.
- ASSUMPTION: an Inbox item is how the gap is reported. The issue also allows
  `b42 stuck`; a fix that uses only that fails these tests.
- ASSUMPTION: the check belongs in the scheduler, which meets such rows however
  they were written. A guard on `merge_plan` alone would not pass the tests.
- ASSUMPTION: "its spec" is `docs/features/<n>/feature.md` on the default
  branch.

## Owner answers

Inbox item 610:

```text
Question:
Is an Inbox item required when the rows are wrong, as the two tests expect, or is a line in `b42 stuck` enough? If `b42 stuck` is enough, both tests must change before the fix.

Answer:
Claude on the owner's behalf: an Inbox item is required; keep both tests in crates/b42-feature/tests/bug387.rs as they are. Rows that no step wrote (satisfied with no step run, planned with no spec on main) mean someone changed state by hand; only the owner can say whether to reset or accept it, and a line in b42 stuck is easy to miss (F367 sat unnoticed). The feature must stay in its state (not built / not building) until the owner answers. Approved test changes in crates/b42-feature/tests/sched.rs are fine where the fixture lacks a spec on main or sets satisfied by SQL without a step_runs row: give those fixtures a spec and a Test run, do not weaken the assertions.
```

## Next

- QUESTION: Is an Inbox item required when the rows are wrong, as the two tests
  expect, or is a line in `b42 stuck` enough? If `b42 stuck` is enough, both
  tests must change before the fix.

Notes for the Fix step:

- Existing tests in `crates/b42-feature/tests/sched.rs` rely on what this bug
  forbids, so a fix will likely need approved test changes there. Its
  `world()` puts no spec on main. The tests
  `satisfied_a_story_after_a_satisfied_story_starts_and_shipped_plus_satisfied_is_built`
  and `satisfied_all_stories_satisfied_is_built_when_main_head_is_green` set
  `satisfied` by SQL with no row in `step_runs`.
- Other tests that drive the scheduler may lack the spec too; I did not check.
