# Fix #145: the guard reads the actual plan usage

## State

- The estimate is gone from the guard, the cost pane and the cost line. With no
  current reading, `b42_runner::plan_usage::refresh` runs
  `claude -p "/usage" --output-format json` (no terminal, stdin closed) and
  records the figures. A failed read starts no run, is shown with its reason,
  and is retried after a minute at the earliest.
- The read happens before a run and in a daemon loop (every 30 s, only when a
  reading is due).
- `main` is merged in (PR #157): the limit is the setting
  `usage_limit_percent`, default 85. The guard, the error text and the panes
  use it against the usage read.
- New migration `0040`: column `plan_usage_readings.read_error`.
- `.cargo/config.toml` sets `B42_USAGE_CLAUDE` to no program, so that nothing
  cargo runs starts the real `claude`. Tests with a fake set it to the fake.
- The migration, `.cargo/config.toml` and `Cargo` files are protected paths, so
  the owner is asked at merge.
- A hanging `claude` is killed after 30 s. The start of its error text is
  stored and shown with anything like a key or token replaced.
- SYS-38 and ADR-0013 are amended.
- The old tests are adapted to the new behaviour. `cargo fmt --all --check`,
  clippy with `-D warnings` and `cargo test --workspace` are green.
- The `Source::Estimate` alias is removed.

## Assumptions

- ASSUMPTION: a `Current session` line without `resets ...` cannot be read. One
  read 54 s after a reset (2026-12-26, 0 %, by the observer's `usage.py`, which
  also needs `resets`) had the time. A window that no session has opened yet
  has not been seen; if the line lacks `resets` then, no run starts until some
  other session opens a window.
- ASSUMPTION: a reset time already past counts as a failed read.
- ASSUMPTION: a read that takes over 30 s has failed.
- ASSUMPTION: the week line is optional; only the session line is required.
- ASSUMPTION: an unbroken stretch of 24 characters or more, or one starting
  with `sk-`, may be a secret.
- ASSUMPTION: the guard's addition for headless runs was an estimate of spent
  usage and goes with the decision. The usage expected of runs in flight stays
  (owner, 2026-12-25).
- ASSUMPTION: the daemon may read as soon as a reading expires, also with no
  run waiting, so that the cost pane has a figure.
- ASSUMPTION: the plan window is the Claude account's, so the daemon reads it
  with the Claude adapter, whatever agent the steps use.

## Owner answers

- The owner's decision of 2026-12-26, from the issue: "read the actual usage,
  do not estimate."

## Next

- A step on another agent than Claude does not read the usage itself; it waits
  for the daemon loop's reading (up to 30 s). Without a daemon it is refused.
- Only the process started is killed on the time limit, not processes it may
  have started itself.
- A headless run's usage is now seen only with the next reading, up to 30
  minutes later. If that is too blind, a run's end could expire the reading.
- `docs/design/look-test.md` still speaks of an estimate in the plan window
  note.
