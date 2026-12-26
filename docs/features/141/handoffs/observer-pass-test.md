# Handoff: Test of observer-pass #141

## State

- Added 20 tests in `crates/b42/tests/observer.rs`. All 20 fail with
  `not yet implemented` in the stub.
- `b42-postgres`, then `cargo nextest run --workspace --profile ci
  --no-fail-fast`: 990 tests run, 970 passed, 20 failed (the new ones),
  1 skipped.
- Stub in `crates/b42/src/observer.rs`: `Memory` and `pass`, body `todo!()`.
- `crates/b42/src/lib.rs`: added the line `pub mod observer;`.
- `stuck.rs` has no stub and no change.
- Demo scenarios covered at the level of one pass: alive, hanging daemon,
  daemon comes back, waiting question, unreadable database. "A daemon that
  keeps crashing" has no test of its own: it needs `b42 supervise` (stories
  `stay-after-giveup` and `observer-timer`), and for one pass it is a silent
  daemon, as in the hanging case.

## Assumptions

- ASSUMPTION: the interface is `b42::observer::pass(connect, &mut memory,
  &notifier) -> Vec<String>`. `connect` is a
  `FnOnce() -> anyhow::Result<PgConnectOptions> + Send + 'static` that may
  block (`b42_store::database_options` reads the Keychain), so `pass` runs it
  off the async thread. `Memory` is `Default`.
- ASSUMPTION: the returned lines have no newlines. Became-stuck lines come in
  the order of the look, then the cleared lines, then the sign of life.
- ASSUMPTION: a became-stuck line holds the thing's reference (for no heartbeat
  `no heartbeat yet`) and not the word `cleared`. A cleared line holds the
  reference and `cleared`.
- ASSUMPTION: the sign of life holds the time of the pass as `YYYY-MM-DD HH:MM`
  in the host's zone. Apart from that, its only number standing alone as a word
  is the number of things in the look (waiting ones included).
- ASSUMPTION: a failed look returns exactly one line that contains
  `cannot read the database`, with no sign of life after it.
- ASSUMPTION: the body of an item holds `since` as `YYYY-MM-DD HH:MM` in the
  host's zone. The daemon's holds `b42 down` and `b42 up`; a step's and an
  entry's hold `repairs nothing` and `pane`, an entry's `PRs pane`.
- ASSUMPTION: title and body together name the reference.
- ASSUMPTION: the toast's title or body names the thing. One toast per new
  item.
- ASSUMPTION: a `daemon` row whose `since` differs from the look's is closed
  and a new item raised in the same pass.
- ASSUMPTION: when the insert of the row fails, `pass` returns without a panic,
  leaves no item and shows no toast; the next pass raises it.
- ASSUMPTION: an item that waited and was answered gives a cleared line, like
  any thing that leaves the look.

## Owner answers

none

## Next

- `b42-inbox` refuses kind `stuck` in `NewItem`: insert the item in `pass`'s
  own transaction. Close as `b42-runner`'s `permission.rs` does: append
  `cleared` to the options, set the answer, a note and `answered_at`.
- `stuck_things.key` is the primary key: delete the old row before the new one.
- Compare `since` as `timestamptz`, null equal to null.
- Two tests take about 10 s once built: the silent server and the way to
  connect that sleeps 16 s. The sleeping one makes its test end after 16 s,
  as the runtime waits for blocking threads.
- `memory` must survive a failed pass unchanged.
