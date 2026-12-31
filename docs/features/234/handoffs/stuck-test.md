# Handoff: story `stuck` of feature #234, Test

## State

- New file `crates/b42/tests/stuck_pause.rs` with 8 tests. No stubs, no
  other change.
- `cargo nextest run -p b42 --test stuck_pause`: all 8 fail on their
  assertions, because the look still lists held entries. The other tests of
  `b42` were not run; no existing file changed.
- Covered: not listed while paused; not listed right after resume; listed 30
  minutes after resume (not at 29); the later of `updated_at` and
  `resumed_at`; the last of several resumes; entries in flight or waiting,
  a run, an item and the daemon unchanged; no `pauses` table and no
  migration; the observer closes the item.
- The last two points pass in part today, so each of those tests first
  asserts that a held entry is left out.

## Assumptions

- ASSUMPTION: "waits for no open item" includes an entry whose asked item is
  answered, as well as one that never asked.
- ASSUMPTION: the `since` and the text of a held entry listed again after a
  resume are not specified, so no test asserts them. Only its key and that
  `b42 stuck` prints one line are asserted.
- ASSUMPTION: the feature's acceptance demo has no scenario for this story;
  the `demo` story runs those.

## Owner answers

none

## Next

- The tests move `resumed_at` and `updated_at` in the database, so the look
  must use the database's `now()` and these columns.
- `look` runs in a read only transaction and must ask whether `pauses`
  exists before it reads it. A query that names a missing table fails even
  inside a branch that is never taken.
