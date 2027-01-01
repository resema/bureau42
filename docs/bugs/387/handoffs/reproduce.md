# Reproduce handoff, bug #387

## State

I made the approved fixture change from Inbox item 718: the `GH` script of
`crates/b42-acceptance/tests/f190.rs` now serves
`docs/features/20/feature.md` (`# Feature`, base64), before `*) missing ;;`.
I changed no assertion and no product code.

- `cargo nextest run -p b42-acceptance --test f190 --profile ci`: 9 run,
  9 passed, 0 skipped, after `cargo build -p b42 -p b42d`.
- `f190_waiting_stories_do_not_block_codex`, which failed in CI, passes.
- `cargo fmt --all --check` is clean.
- The default cargo cache is read-only here, so I set
  `CARGO_HOME=/tmp/cargo-home`.
- I did not run the whole workspace or clippy in this run.

Earlier Reproduce runs made the fixture changes of Inbox items 616 to 622, 658
and 689; earlier versions of this file in git list them.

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

- Inbox item 718 (Claude on the owner's behalf): "yes", a fixture change only.
  Serve the spec of feature 20 from the fake `gh`, change no assertion, run all
  9 `f190` tests and report the result here.

## Next

The approved test change is in, and the one failure named in `fix.md` no longer
occurs in the `f190` run above. See `fix.md` for what the fix does and what it
assumes; its QUESTION is answered by item 718. Item 658 still applies: the
merge queue renumbers the migration, and the merge goes to the owner.
