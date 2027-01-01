# Reproduce handoff, bug #387

## State

I made the approved fixture change from Inbox item 658:
`crates/b42/tests/bug386.rs` now puts `docs/features/3/feature.md` (a title
line) in the fake's `files`. I changed no assertion and no product code.

- `cargo fmt --all --check` is clean.
- `cargo nextest run -p b42 --test bug386 --profile ci`: 2 run, 2 passed.
- The default cargo cache is read-only here, so I set
  `CARGO_HOME=/tmp/cargo-home`.
- I did not run the whole workspace or clippy in this run.

Earlier Reproduce runs made the fixture changes of Inbox items 616 to 622; the
previous version of this file in git lists them.

Which path set F367's stories `satisfied`, from reading the code (an earlier
Reproduce run, not checked again):

- Only `StoryLane::satisfied` (`story.rs`) writes `satisfied`. It follows a
  Test run and saves a handoff. F367's stories had none.
- The scheduler sets `started_at` before a first run, and F367 had none.
- No Inbox answer writes `satisfied`.
- `planned` is set only by `merge_plan` (`cut.rs`), after the plan pull request
  is merged. The issue says no spec PR exists.

## Assumptions

- ASSUMPTION: F367's rows were written outside bureau42's lanes, by hand or by
  another program with database access. No run saw the live database or the
  rows kept outside git.
- ASSUMPTION: the two `bug386` failures in the CI log came from the missing
  spec on the fake main, since both tests pass with it added.

## Owner answers

- Inbox item 658 (Claude on the owner's behalf): "yes", a fixture change only,
  change no assertion. Main now has another migration with this PR's number;
  the merge queue moves this PR's migration to the next free one. Do not name
  the old number in docs or code comments of this fix. The migration is a
  protected path, so the merge goes to the owner.

## Next

The approved test change is in; item 658 asks for no other one. Do not renumber
the migration by hand, as item 658 leaves that to the merge queue. See
`fix.md` for what the fix does and what it assumes.
