# Handoff: Design #141

## State

- Added ADR-0023: an observer task in `b42 supervise`, one read only look
  shared with `b42 stuck`, the new item kind `stuck`, the table `stuck_things`,
  and a supervisor that stays after giving up.
- Added `docs/arc42/05-building-blocks.md`, `06-runtime-view.md` and
  `08-crosscutting-concepts.md`. No arc42 section besides the ADRs existed, so
  they describe this feature only. Sections 3, 4 and 7 were not written.
- The issue says "one command, no migration, no change to the daemon". The
  approved intent and the owner's note replace that: there is an observer and a
  migration. `b42d` itself still does not change.
- Read from the code and documents only. Nothing was run or tested. No code,
  requirement or feature document changed.

## Assumptions

- ASSUMPTION: the names `stuck.rs`, `observer.rs`, `stuck_things`, the kind
  `stuck`, the closing answer `cleared` and migration number 0039.
- ASSUMPTION: a stuck thing is known by its key and `since`, so one that got
  stuck again while no observer ran gets a new item.
- ASSUMPTION: while a deploy excuses the daemon, the observer neither clears
  nor raises anything about it.
- ASSUMPTION: the raise rule is applied at every look, so a step or queue entry
  still stuck after its question was answered then gets an item.
- ASSUMPTION: the observer's items carry no `repo_id`, and their subject is the
  SYS-60 reference.
- ASSUMPTION: the advice in an item is `b42 down` and `b42 up` for the daemon,
  and where to watch for a step or queue entry.
- ASSUMPTION: the time on the pane while the database cannot be read comes from
  the host's clock (`libc`, already a dependency).
- ASSUMPTION: a supervisor that cannot start `b42d` at all exits as before.
- ASSUMPTION: the assumptions of the feature document and the Shape handoff
  hold.

## Owner answers

- The owner's note of 2026-12-26, as quoted in the Shape handoff: the observer
  is shown on the daemon pane and sends a message to the Inbox; it runs in `b42
  supervise`, outside `b42d`; one open item per stuck thing; an unanswered one
  closes by itself; a waiting Inbox item and an unreadable database show on the
  pane only; it repairs nothing; a migration is allowed for a new item kind.

## Next

For Cut and Build:

- `sys65_after_three_crashes_it_stops_and_says_why`
  (`crates/b42/tests/supervise.rs`) must change with the give-up behaviour; the
  story that does it must name the test. The other tests there need
  `B42_DATABASE_URL` set so that they cannot reach the live database.
- The kind `stuck` needs the check constraint of `inbox_items` replaced. It is
  inserted by the observer directly; `b42 inbox add` need not offer it.
- `b42d`'s feed keeps row 1 of the same pane (`crates/b42d/src/feed.rs`). Write
  each observer line in one call. How the two look together was not tried.
- Another feature may take migration number 0039 first; use the next free one.

For the owner:

- A step that waits for a permission shows on the pane but gets no item from
  the observer. A waiting deploy question, the case that started this, gets a
  pane line only, as the feature document says.
