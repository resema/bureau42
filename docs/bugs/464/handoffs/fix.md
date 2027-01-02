# Bug #464: fix handoff

## State

- Done as the owner answered in inbox item 743:
  - The Check cap is gone: `CHECK_BUDGET_TOKENS` and its `ASSUMPTION` are
    removed from `crates/b42-runner/src/spec.rs`, and the cap from
    `crates/b42-wire/src/agent.rs`. Check now gets the step budget.
  - The over-budget message names `run.spec.budget_tokens`, the budget the
    run was held to.
- **CI will be red on this commit.** `crates/b42-wire/tests/bug464.rs` does
  not compile: it imports the removed constant. This includes the failing
  test named in the task, which also expects the old refusal at 2,126,207
  tokens. I did not change the file.
- Checked with a temporary copy of that test, changed as proposed under
  `## Next`, and deleted afterwards. Its three cases passed: 2,126,207 and
  7,999,999 tokens are not refused, and 8,126,207 is refused with "token
  budget of 8000000 used up (8126207 tokens)".
- `-p b42-runner -p b42 -p b42-agents -p b42d -p b42-acceptance`: 537 tests
  passed, 1 skipped.
- `-p b42-wire`, every target but `bug464`: 218 tests passed, including the
  three temporary ones.
- `cargo clippy -p b42-runner -p b42-wire` (without test targets) and
  `cargo fmt --all --check` are clean.
- Cargo ran with `CARGO_HOME=/tmp/cargo-home`; the default one was not
  writable.

## Assumptions

- ASSUMPTION: "the step budget (8,000,000)" means the configured step budget,
  8,000,000 on the daemon of the report. Where nothing is configured, the
  default of 5,000,000 now applies to Check too.
- ASSUMPTION: ADR-0011's "its own token budget" (decision 1) gives no number
  and can be read as a budget per run, so I left the ADR as it is.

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
TEST CHANGE: crates/b42-wire/tests/bug464.rs:9: drop the import of `CHECK_BUDGET_TOKENS`; at line 75 use `STEP_BUDGET - 1`; at line 81 use 8,126,207 tokens; at line 86 expect "token budget of 8000000 used up (8126207 tokens)"; reword the comment at lines 1-2, as Check has no smaller budget any more. The usage has to change too: with only the expected number updated, 2,126,207 tokens is under the budget and nothing is refused.

Answer:
yes: Claude on the owner's behalf: change the test as proposed. It follows the owner's answer on 743 (Check uses the 8,000,000 step budget) and keeps all three checks: below, just below, and over the budget with the message naming the budget held to.
```

## Next

- QUESTION: TEST CHANGE: crates/b42-wire/tests/bug464.rs:9: drop the import
  of `CHECK_BUDGET_TOKENS`; at line 75 use `STEP_BUDGET - 1`; at line 81 use
  8,126,207 tokens; at line 86 expect "token budget of 8000000 used up
  (8126207 tokens)"; reword the comment at lines 1-2, as Check has no smaller
  budget any more. The usage has to change too: with only the expected number
  updated, 2,126,207 tokens is under the budget and nothing is refused.
- `crates/b42-feature/tests/check.rs:390` still has "token budget of 2000000
  used up". It is the text of a scripted fake failure, passes as it is and
  needs no change.
