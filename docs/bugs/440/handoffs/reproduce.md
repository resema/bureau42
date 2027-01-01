# Bug #440: reproduce handoff

## State

Cause: the test waits on `pool.close().await` while it still holds `conn`
from `pool.acquire()`. It is not a sleep, a poll or the shared database.
Three tests in `crates/b42-inbox/tests/author.rs` do this:

- `sys95_sys10_an_answer_carries_its_author_and_the_first_one_wins`
- `sys95_bureau42_answers_under_the_same_rules_as_the_owner`
- `sys95_an_item_view_says_who_answered`

Why it comes and goes (read in sqlx-core 0.8.6, `pool/inner.rs` and
`pool/connection.rs`): `close()` waits for all permits of the pool. The held
connection keeps one. Closing an idle connection releases a permit that the
idle connection did not hold, which makes up for it. With no idle connection
at that moment, `close()` waits for ever.

Added: `crates/b42-inbox/tests/pool_close.rs`, test
`bug440_no_test_closes_a_pool_while_it_holds_a_connection`. It reads the
sources of `crates/*/tests/**` and fails on `author.rs` lines 104, 133 and
163. It fails on every run and passes once `conn` is dropped first. The bug is
not fixed and no existing test is changed.

Checked by hand, not committed: with `.max_connections(2)` in `setup()` of
`author.rs`, all three tests time out at 60 s. With the committed 3 they
passed here in under 0.4 s. The 2 is not committed because CI rejected the
previous attempt for failing tests that the commit did not add.

Other test files: no other connection from `pool.acquire()` is held across a
pool close. These looked alike and are fine:

- `crates/b42-queue/tests/queue.rs` and `crates/b42-wire/tests/daemon.rs`:
  `held.detach()` and `other.detach()` free the pool slot first.
- `crates/b42-store/tests/bug233.rs` and `adoptions.rs`: the connections are
  temporaries that end with their statement.

## Assumptions

- ASSUMPTION: a check of the test sources is an acceptable failing test. A
  test that only repeats the hang would stay red after the fix.
- ASSUMPTION: the CI timeouts named in the issue and in the previous attempt
  are this hang. Only the run with two connections was reproduced here.

## Owner answers

- Inbox item 703 (signed "Claude on the owner's behalf"): no retry; leave
  `.config/nextest.toml` unchanged; fix with `drop(conn)` before
  `pool.close().await` in all three sys95 tests; keep the pool at two
  connections; run all three under the ci profile; fix the same pattern in
  other `crates/*/tests/**` files and list them in the handoff.

## Next

- Fix step: in `author.rs` add `drop(conn);` before `pool.close().await` in
  the three tests, and set `.max_connections(2)` in `setup()`. The new test
  does not check the pool size.
- No other file needs the fix.
- The three old tests are unchanged here, so they can still time out by
  chance in the CI run of this commit.
- The new test is a text check. It follows `let` bindings from
  `pool.acquire()`, not connections returned by a helper function, and not
  open transactions.
