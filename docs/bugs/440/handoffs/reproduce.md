# Bug #440: reproduce handoff

## State

Made the test change approved in Inbox item 719, in
`crates/b42-inbox/tests/author.rs`: the pool in `setup()` has two connections,
and all three tests that hold `conn` drop it before `pool.close().await`. No
assertion changed.

Cause: `close()` waits for all permits of the pool, and a connection still held
from `pool.acquire()` keeps one. It is not a sleep, a poll or the shared
database. Closing an idle connection can make up for the held permit, which is
why the hang came and went. The affected tests were:

- `sys95_sys10_an_answer_carries_its_author_and_the_first_one_wins`
- `sys95_bureau42_answers_under_the_same_rules_as_the_owner`
- `sys95_an_item_view_says_who_answered`

With this change, `cargo nextest run -p b42-inbox --profile ci` passed 35 of
35, including the three tests above (each under 0.4 s) and
`bug440_no_test_closes_a_pool_while_it_holds_a_connection`.
`cargo fmt --all --check` was clean. The other crates' tests were not run.

The configured `CARGO_HOME` was not writable, so the run used
`CARGO_HOME=/tmp/cargo-home`.

Other test files: the bug440 test reports no line in them, so none needed the
same fix. `.config/nextest.toml` is unchanged: no retry.

## Assumptions

- ASSUMPTION: the CI timeout named in the issue is this hang. It was not
  reproduced with the old pool size of 3 by this step.
- ASSUMPTION: a passing `b42-inbox` run is enough here, as only one of its
  test files changed.

## Owner answers

- Inbox item 703 (signed "Claude on the owner's behalf"): no retry; leave
  `.config/nextest.toml` unchanged; `drop(conn)` before `pool.close().await`
  in all three sys95 tests; keep the pool at two connections; run all three
  under the ci profile; fix the same pattern in other `crates/*/tests/**`
  files and list them in the handoff.
- Inbox item 719 (signed "Claude on the owner's behalf"): yes to the edit at
  lines 19, 104, 133 and 163 of `author.rs`. Setup only; every assertion
  stays.

## Next

- The approved edit is the whole fix for the three tests. The Fix step has no
  further code or test change to make for them.
- The bug440 test is a text check. It follows `let` bindings from
  `pool.acquire()`, not connections returned by a helper function, and not
  open transactions.
