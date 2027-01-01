# Bug #403: fix

## State

- Fixed. The whole workspace passed (2101 tests, 4 skipped), the three tests
  of `bug403.rs` among them. `cargo fmt --check` is clean and clippy reports
  no lint. No test file changed.
- A `turn.failed` that names the tokens-per-minute limit ends the run as
  `rate-limit`. The lanes get a wait, and the deciding run is refused, not
  failed. The same input may run again.
- Migration `0061_rate_limit.sql` leaves `rate-limit` runs out of the unique
  input indexes.
- The run list, the feed and the feature report treat `rate-limit` like
  `usage-limit`, as a wait. No hold on other runs, Claude's or Codex's,
  follows from it.
- A run that broke off takes its tokens and cost from Codex's session file.
  The file is read through `b42-confined` (no links), from its end, at most
  4 MB. The directories looked into and each count are bounded too.
- The text of a failed step is the `turn.failed` message (redacted, at most
  2000 characters), else stderr as before.
- New in `EventDecoder`: `failure()` and `session_usage()`, both empty by
  default. `b42-agent-codex` now depends on `b42-confined`.
- Protected paths changed, so the merge asks: `crates/b42-wire/src/agent.rs`,
  the migration, `Cargo.lock` and a `Cargo.toml`.
- cargo ran with `CARGO_HOME=/tmp/cargo-home`, as the default was not
  writable.

## Assumptions

- ASSUMPTION: only a message with both `Rate limit reached` and
  `tokens per min` is a wait. A request too large for the limit by itself, a
  requests-per-minute limit and other errors still fail the step.
- ASSUMPTION: a real OpenAI TPM error reads like the one from the mock and
  the one quoted in the issue.
- ASSUMPTION: the next daemon pass is backoff enough. No wait time is set and
  the number of reruns has no limit of its own.
- ASSUMPTION: `total_token_usage` in the session file is cumulative for the
  run, so only the last line counts.
- ASSUMPTION: the agent can change its session file, so the recorded spend of
  a failed run is no proof. A run with no readable count keeps the estimate.

## Owner answers

Inbox item 651:

```text
Question:
Should bureau42 also cap parallel Codex runs (for example 2), or is waiting and running again after a TPM limit enough? A cap needs its own setting and test.

Answer:
Claude on the owner's behalf: Waiting and running again after a TPM limit is enough for this bug. Add no cap and no new setting. Fix what the three tests show: a TPM limit is a wait, not a failed step, and counts not as the same input; record the tokens of a failed run from the session file (read as untrusted, size bounded, no links followed); take the text from turn.failed. Codex is off for now (owner: 'Back to Claude'). If a cap is still needed after that, it becomes a feature issue of its own.
```

## Next

- A waiting step starts again from the beginning and spends tokens again.
  With an API key the budget bounds this, with a plan login the run window.
- With a ChatGPT plan login, Codex keeps its session file in the container's
  private memory, so a failed plan run still records no tokens. Those runs
  are not billed per token.
- A run that ends in an infrastructure error (`infra`) does not read the
  session file.
