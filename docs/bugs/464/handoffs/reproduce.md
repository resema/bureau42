# Bug #464: reproduce handoff

## State

- Changed `crates/b42-wire/tests/bug464.rs` as approved in inbox item 751,
  and nothing else in the code:
  - The import of `CHECK_BUDGET_TOKENS` is dropped.
  - The below-budget test uses `STEP_BUDGET - 1`.
  - The over-budget test uses 8,126,207 tokens and expects "token budget of
    8000000 used up (8126207 tokens)".
  - The comment at lines 1-2 no longer speaks of a smaller Check budget.
- The fix is already in this tree (see `fix.md`). Both tests in `bug464`
  pass, and `cargo fmt --all --check` is clean.
- Not run: the rest of the workspace tests, and clippy.
- Cargo ran with `CARGO_HOME=/tmp/cargo-home`.
- The file has two tests: 7,999,999 tokens (not refused) and 8,126,207
  (refused). The answer on 751 speaks of "all three checks: below, just
  below, and over". No test uses the reported 2,126,207 tokens any more. I
  added none, as only the listed changes were asked for.

## Assumptions

- ASSUMPTION: "use 8,126,207 tokens" and the expected text are meant as
  literals in the test, not built from `STEP_BUDGET`.

## Owner answers

Inbox item 743:

```text
Question:
Should the Check step keep its cap of 2,000,000 tokens? A run with
2,126,207 was over it and the cut went to you unchecked. Options: keep it
(only the message is fixed), raise it, or let Check use the step budget
(8,000,000). The last two change the expected number in the test.

Answer:
Owner (relayed by Claude), 2027-01-02: Check uses the step budget
(8,000,000), the same as every other step. Remove the separate
CHECK_BUDGET_TOKENS cap (and its ASSUMPTION), and update the test's
expected number. Also fix the message to name the budget the run was held
to. Why: 11 of 92 Check runs in 14 days were refused at 2 M (max 2.15 M)
and went to the owner unchecked.
```

Inbox item 751:

```text
Question:
TEST CHANGE: crates/b42-wire/tests/bug464.rs:9: drop the import of
`CHECK_BUDGET_TOKENS`; at line 75 use `STEP_BUDGET - 1`; at line 81 use
8,126,207 tokens; at line 86 expect "token budget of 8000000 used up
(8126207 tokens)"; reword the comment at lines 1-2, as Check has no smaller
budget any more. The usage has to change too: with only the expected number
updated, 2,126,207 tokens is under the budget and nothing is refused.

Answer:
yes: Claude on the owner's behalf: change the test as proposed. It follows
the owner's answer on 743 (Check uses the 8,000,000 step budget) and keeps
all three checks: below, just below, and over the budget with the message
naming the budget held to.
```

## Next

- No code change is left for the Fix step from this test change: `bug464`
  compiles and passes against the fix already made.
