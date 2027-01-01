# Handoff: Accept #190

## State

- `crates/b42-acceptance/tests/f190.rs` holds nine tests, one per scenario of
  the demo. All nine pass here with `cargo nextest run -p b42-acceptance
  --profile ci -E "binary(f190)"`, after `cargo build -p b42 -p b42d`.
- `cargo clippy -p b42-acceptance --all-targets -- -D warnings` passes. The
  full test command was not run; CI runs it.
- Each test runs the built `b42d` on a test schema. `gh`, `docker`, `security`
  and `herdr` are shell scripts written by the test, and GitHub's repository
  is a local bare one. No production code or configuration changed.

The scenario each test covers (names start with `f190_`):

- `codex_starts_while_claudes_window_is_full`: "Codex starts while Claude's
  window is full".
- `both_run_at_once`: "both run at once".
- `claude_stays_interactive_beside_codex`: "Claude stays interactive beside
  Codex".
- `codex_runs_take_nothing_from_claudes_window`: "Codex runs take nothing from
  Claude's window".
- `the_daily_codex_budget_is_used_up`: "the daily Codex budget is used up".
- `the_monthly_codex_budget_is_used_up`: "the monthly Codex budget is used
  up".
- `a_waiting_bug_put_first_holds_no_codex_run`: "a waiting bug put first holds
  no Codex run (needs F188)".
- `waiting_stories_do_not_block_codex`: "waiting stories do not block Codex".
- `both_limits_on_screen`: "both limits on screen".

## Assumptions

- ASSUMPTION: the stand-ins behave as the real programs do in what the daemon
  asks of them. No real Docker, Codex, Claude, herdr or GitHub was used, so the
  tests do not show that a real Codex run works.
- ASSUMPTION: a Given that names work part-way through its lane (a bug whose
  next step is fix, a feature at Shape, stories in `building` or `ready`) may
  be written straight into the database.
- ASSUMPTION: "the Shape pane takes typing" holds when the command the daemon
  gave that pane, fed a line, puts the line into the run's `typed_text`. The
  TTY of a real `docker attach` is not covered.
- ASSUMPTION: the board and the cost pane may be drawn from `b42-board`'s
  public loaders and renderers, 220 by 60, not in a terminal. `b42 cost
  --line` is run as the built program.
- ASSUMPTION: "just under its limit" is 84 % of 85 %, where room set aside for
  one more run would hold the Claude run.
- ASSUMPTION: the log names a budget when it says "daily Codex budget" or
  "monthly Codex budget".
- ASSUMPTION: in "both limits on screen" a rerun of the finished bug step may
  be going on; a run going on is not yet spend.
- ASSUMPTION: three tests file work after the first pass and wait for the
  next one, about 30 s each. The limit of a test in CI is 60 s.

## Owner answers

- Note given with this retry, written by "Claude on the owner's behalf":
  "retry. #401 is closed (Inbox 662, 671). If
  f190_a_waiting_bug_put_first_holds_no_codex_run is red again, let the new
  bug take it."

## Next

- `f190_a_waiting_bug_put_first_holds_no_codex_run` is green here, so this run
  gives no reason for a new bug. Why it was red before was not looked into;
  the earlier attempt's test is not on this branch.
- The board writes Claude's share as `42%`, the cost pane and the cost line as
  `42 %`. The test takes both.
