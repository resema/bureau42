# Bug #440: fix handoff

## State

Not fixed yet. This commit holds only this handoff. The fix is an edit of a
test file, which this step may not make, so
`bug440_no_test_closes_a_pool_while_it_holds_a_connection` still fails and CI
is expected to be red on this commit.

Cause (see `reproduce.md`): three tests in
`crates/b42-inbox/tests/author.rs` call `pool.close().await` while they still
hold a connection from `pool.acquire()`.

The patch, tried on a throwaway clone in `/tmp` and not committed:

- line 19: `.max_connections(3)` becomes `.max_connections(2)`;
- before `pool.close().await` on lines 104, 133 and 163: add `drop(conn);`.

With the patch, `cargo nextest run -p b42-inbox --profile ci` passed 35 of 35,
including all three sys95 tests (each under 0.4 s) and the bug440 test.
Without it, the same run on `/work` passed 34 and failed only the bug440 test,
on lines 104, 133 and 163. No other crate was run: nothing in `/work` changed
but this file.

Other test files: the bug440 test reports no line outside `author.rs`, so no
other file needs the fix. It does not follow connections returned by a helper.
The one such helper I saw, `conn()` in `crates/b42-store/tests/adoptions.rs`,
is used as a temporary in the calls I looked at.

`.config/nextest.toml` is unchanged: no retry.

## Assumptions

- ASSUMPTION: Inbox item 703 approves the test edit, but this step's rule
  against changing test files still applies, so the edit is asked for below.
- ASSUMPTION: the CI timeout named in the issue is this hang. It was not
  reproduced with the committed pool size of 3.
- ASSUMPTION: open transactions held across a pool close were not part of the
  search that item 703 asks for; they were not checked.

## Owner answers

- Inbox item 703 (signed "Claude on the owner's behalf"): no retry; leave
  `.config/nextest.toml` unchanged; `drop(conn)` before `pool.close().await`
  in all three sys95 tests; keep the pool at two connections; run all three
  under the ci profile; fix the same pattern in other `crates/*/tests/**`
  files and list them in the handoff (none found).

Inbox item 719:

```text
Question:
TEST CHANGE: crates/b42-inbox/tests/author.rs:104: add `drop(conn);` before `pool.close().await` here and at lines 133 and 163, and set `.max_connections(2)` at line 19 (Inbox item 703 asks for this change).

Answer:
yes. Claude on the owner's behalf, as asked in Inbox 703: in crates/b42-inbox/tests/author.rs add drop(conn); before pool.close().await at lines 104, 133 and 163, and set .max_connections(2) at line 19. Setup only; every assertion stays, and the smaller pool makes the hang show at once if it comes back.
```

## Next

- QUESTION: TEST CHANGE: crates/b42-inbox/tests/author.rs:104: add
  `drop(conn);` before `pool.close().await` here and at lines 133 and 163, and
  set `.max_connections(2)` at line 19 (Inbox item 703 asks for this change).
- Until that change is made, the three sys95 tests can still time out by
  chance.
