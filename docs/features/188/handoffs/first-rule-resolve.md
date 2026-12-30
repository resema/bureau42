# Resolve first-rule of #188: handoff

## State

- Merged `origin/main` into `story/188/first-rule`.
- One text conflict, the table list in `crates/b42-store/tests/schema.rs`. It
  now has both the four `auto_*` tables of `main` and `bug_first`.
- `main` added its own migration `0045` (and `0046`, `0047`), so this story's
  migration is renamed from `0045_bug_first.sql` to `0049_bug_first.sql`. Its
  content is unchanged. The build and test handoffs still say `0045`.
- `b42-postgres`, then `cargo nextest run --workspace --profile ci`: 1238
  passed, 3 skipped.
- `first.rs` is unchanged.

## Assumptions

- ASSUMPTION: the pause (#234) is not to be added here. arc42 05 on `main`
  lists it as the first wait, and says that if `first.rs` is merged before #234
  is built, #234 adds it in a story of its own. I found no `pause` module or
  `pauses` table in `crates/`.
- ASSUMPTION: a database that had already applied this branch's `0045` does not
  need handling, as the branch was never merged or released.

## Owner answers

none

## Next

- #234 needs the extra story after `record` if this story merges first: it makes
  `waits_for` ask `pause::current` first, with a test (arc42 05 "What it waits
  for").
- arc42 08 "Limits per agent CLI (F190)" on `main` says a bug put first holds
  runs only while the gate would let its own step start. `holds` here follows
  this story's spec and does not judge the gate. `waits_for` judges only
  Claude's limits. F190 or a later story of #188 has to settle how they meet.
