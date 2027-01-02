# Bug #464: reproduce handoff

## State

- Reproduced in `crates/b42-wire/tests/bug464.rs`. With a step budget of
  8,000,000, a Check run that uses 2,126,207 tokens fails with "token budget
  of 8000000 used up (2126207 tokens)", the text of Inbox 740.
- Cause: `AgentRunner::execute_past` (`crates/b42-wire/src/agent.rs`) caps the
  Check step at `CHECK_BUDGET_TOKENS` (2,000,000, `b42-runner/src/spec.rs`).
  The runner refuses on that cap, but the message prints
  `self.budget_tokens`, the uncapped budget of the other steps.
- So the usage number is right and the budget number is wrong. The 2,000,000
  budget really was used up.
- `a_check_step_over_its_budget_is_refused_naming_that_budget` fails.
- `a_check_step_below_its_budget_is_not_refused` passes.
- `-p b42-wire -p b42d -p b42-acceptance`: 291 tests, 290 passed, only the
  new failing one failed. It needed `cargo build --workspace` first.
- Clippy on the new test and `cargo fmt --all --check` are clean.
- `CARGO_HOME` (`/home/claude/.cargo`) was not readable, so cargo ran with
  `CARGO_HOME=/tmp/cargo-home`.
- The bug is not fixed.

## Assumptions

- ASSUMPTION: the run behind Inbox 740 had a step budget of 8,000,000, as the
  message says, and the Check cap of 2,000,000 applied.
- ASSUMPTION: the Check cap stays, so "its budget" in the expected behaviour
  means 2,000,000. The test expects that number in the message.
- ASSUMPTION: a test through `AgentRunner` with a fake container counts as the
  "unit test" the issue asks for; the message is built there.

## Owner answers

Inbox item 743:

```text
Question:
Should the Check step keep its cap of 2,000,000 tokens? A run with 2,126,207 was over it and the cut went to you unchecked. Options: keep it (only the message is fixed), raise it, or let Check use the step budget (8,000,000). The last two change the expected number in the test.

Answer:
Owner (relayed by Claude), 2027-01-02: Check uses the step budget (8,000,000), the same as every other step. Remove the separate CHECK_BUDGET_TOKENS cap (and its ASSUMPTION), and update the test's expected number. Also fix the message to name the budget the run was held to. Why: 11 of 92 Check runs in 14 days were refused at 2 M (max 2.15 M) and went to the owner unchecked.
```

## Next

- Fix: name the budget the run was held to (`spec.budget_tokens` after the
  cap) in the message, not `self.budget_tokens`.
- `Usage::total_tokens` counts cache reads and writes too, so 2,000,000 is
  reached sooner than input plus output alone would suggest.
- ADR-0011 gives Check "its own token budget" without a number. The 2,000,000
  is marked `ASSUMPTION` in `spec.rs`, to be measured.
- QUESTION: Should the Check step keep its cap of 2,000,000 tokens? A run
  with 2,126,207 was over it and the cut went to you unchecked. Options: keep
  it (only the message is fixed), raise it, or let Check use the step budget
  (8,000,000). The last two change the expected number in the test.
