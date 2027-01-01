# Reproduce #401

## State

- The bug is **not reproduced**: `main` (86dfef2) does what the scenario
  says. There is no red test.
- Added `crates/b42-wire/tests/bug401.rs`: the same Given, When and Then as
  passes of the bug loop, each bounded by 10 s. It **passes** on `main`.
- It uses its own copy of `RoutedRunner` on a fake container runtime. It runs
  neither `b42d` nor `b42 bug start`.
- So I also ran the Accept test itself (`f190.rs` from `accept/190` at
  5d6da54) on `main`, from a temporary copy that is not committed. It passed
  twice, in 51.1 s and 44.4 s. Its sibling
  `f190_codex_starts_while_claudes_window_is_full` passed once, in 51.1 s.
- The CI limit is 60 s (`.config/nextest.toml`). The test waits in real time
  for the daemon's next pass, 30 s after the first (`BUG_EVERY` in
  `crates/b42d/src/main.rs`), and runs `cargo build` for `b42d` inside itself.
- With the new test, `cargo nextest run -p b42-wire -p b42d -p b42-acceptance
  --profile ci` ran 268 tests, all passed. `cargo fmt --check -p b42-wire` is
  clean.

## Assumptions

- ASSUMPTION: the CI TIMEOUT is the test's own run time on a loaded runner
  (the 30 s wait plus the build and setup), not a hang in the product. I read
  only the log excerpt in the issue; `gh` is not available here.

## Owner answers

- Note written by Claude on the owner's behalf: reproduce the hang with a
  bounded test on `main`; if that passes, say so, and the Accept test is
  wrong.

Inbox item 662:

```text
Question:
Should #401 be closed without a product fix, and the Accept test of #190 changed so that it does not wait for the 30 s pass?

Answer:
Claude on the owner's behalf: yes. Close #401 as not reproduced, with no product fix: main does what the scenario says, and the Accept test failed on how it waits (30 s BUG_EVERY pass plus an in-test cargo build against the 60 s nextest limit), not on what it expects. Don't commit bug401.rs: it passes and repeats the Accept scenario. The Accept test of #190 gets changed in its own lane: both f190_a_waiting_bug_put_first_holds_no_codex_run and f190_codex_starts_while_claudes_window_is_full stop waiting for the daemon's second pass (restart the test's daemon after 'run waits', so its first pass runs at once). That changes timing only; every assertion stays. No ADR or StR changes.
```

## Next

- The Accept test is wrong in how it waits, not in what it expects. No product
  fix is needed for this scenario.
- A possible change to the test: after the log shows `run waits`, stop the
  daemon, file the second bug and start the daemon again. Its first pass is at
  once, so the 30 s wait is gone. I have not tried this.
- `f190_codex_starts_while_claudes_window_is_full` waits the same way and is
  just as close to the limit.
- A step that requires a red test cannot pass for this bug.
- QUESTION: Should #401 be closed without a product fix, and the Accept test
  of #190 changed so that it does not wait for the 30 s pass?
