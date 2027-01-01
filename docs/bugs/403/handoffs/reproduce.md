# Bug #403: reproduce

## State

- Added `crates/b42-wire/tests/bug403.rs` with three tests. All three fail:
  - `a_tokens_per_minute_limit_is_a_wait_and_not_a_failed_step`: the step is
    `Failed { AgentError }`.
  - `a_failed_codex_run_records_the_tokens_it_used`: `tokens_in`,
    `tokens_out` and `cache_read` are 0, not 10000, 500 and 60000.
  - `the_text_of_a_failed_codex_step_is_the_turn_failed_message`: the text is
    the stdin notice.
- Tests of `b42-wire`, `b42d` and `b42-acceptance`: 259 passed, only these 3
  failed. `cargo clippy -p b42-wire --tests` was clean.
- No product code changed. The bug is not fixed.
- The fake data is recorded from `codex` 0.180.0 against a local mock API, not
  from OpenAI or the transcripts of runs 847 to 854. Seen there:
  - `turn.failed` has `error.message` only: no `usage` and no error code.
  - The session file under `$HOME/.codex/sessions/` has `token_count` lines
    with the run's tokens, also for a run that failed.
  - The stdin notice goes to stderr although the prompt is an argument.
- Causes, from reading the code:
  - `crates/b42-agent-codex/src/decode.rs` reads `turn.failed` only with a
    plan login, and then only for a usage limit.
  - Tokens are counted only from `turn.completed`, which a failed run lacks.
  - `crates/b42-wire/src/agent.rs` takes the failure's text from stderr.
- `/home/claude/.cargo/registry` was not writable, so cargo ran with its own
  `CARGO_HOME` under `/tmp`.

## Assumptions

- ASSUMPTION: a TPM limit is reported as a wait (`PlanWindowHeld`), like a hit
  usage limit (#159), and the next pass starts the same input again. A fix
  that only retries inside one run would not pass the first test.
- ASSUMPTION: the fix takes a failed run's tokens from Codex's session file.
  Stdout does not carry them.
- ASSUMPTION: `total_token_usage` is cumulative for the run. Codex repeats the
  line on each reconnect, so the lines must not be summed.
- ASSUMPTION: a real OpenAI TPM error gives the same events as the mock. Its
  message matches the one quoted in the issue.

## Owner answers

Inbox item 651:

```text
Question:
Should bureau42 also cap parallel Codex runs (for example 2), or is waiting and running again after a TPM limit enough? A cap needs its own setting and test.

Answer:
Claude on the owner's behalf: Waiting and running again after a TPM limit is enough for this bug. Add no cap and no new setting. Fix what the three tests show: a TPM limit is a wait, not a failed step, and counts not as the same input; record the tokens of a failed run from the session file (read as untrusted, size bounded, no links followed); take the text from turn.failed. Codex is off for now (owner: 'Back to Claude'). If a cap is still needed after that, it becomes a feature issue of its own.
```

## Next

- For the fix: the run that waits must not count as "same input". Today only
  `usage-limit` is excluded (`same_input` in
  `crates/b42-runner/src/runner.rs`; check the unique indexes too). Check that
  a Codex wait does not hold Claude runs.
- For the fix: the session file is in a home the agent can write to. Read it as
  untrusted input (no links followed, size bounded).
- No test covers a cap on parallel Codex runs or a backoff time.
- QUESTION: Should bureau42 also cap parallel Codex runs (for example 2), or
  is waiting and running again after a TPM limit enough? A cap needs its own
  setting and test.
