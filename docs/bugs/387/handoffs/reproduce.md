# Reproduce handoff, bug #387

## State

I made the approved fixture change from Inbox item 689:
`World::new` in `crates/b42-acceptance/tests/f234.rs` now puts
`docs/features/1/feature.md` (a title line) in the fake's `files`. I changed
no assertion and no product code.

- `cargo fmt --all --check` is clean.
- `cargo nextest run -p b42-acceptance --test f234 --profile ci`: 4 run,
  4 passed, after `cargo build -p b42`.
- The default cargo cache is read-only here, so I set
  `CARGO_HOME=/tmp/cargo-home`.
- I did not run the whole workspace or clippy in this run.

Earlier Reproduce runs made the fixture changes of Inbox items 616 to 622 and
658; earlier versions of this file in git list them.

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

## Owner answers

- Inbox item 689 (Claude on the owner's behalf): "yes", a fixture change only.
  The fake main gets the spec that a planned feature needs now; every assertion
  of `f234` stays.

## Next

The approved test change is in, and the `f234` failures named in `fix.md` no
longer occur on this tree. See `fix.md` for what the fix does and what it
assumes; its QUESTION is answered by item 689. Item 658 still applies: the
merge queue renumbers the migration, and the merge goes to the owner.
