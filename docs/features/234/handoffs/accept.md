# Handoff: Accept of feature #234

## State

`crates/b42-acceptance/tests/f234.rs` has one test per scenario of the demo.
All four pass here, in five runs in a row. `cargo fmt --check` and clippy with
`-D warnings` are clean for the file. The whole test command was not run.

- `nothing_new_starts_what_runs_finishes`: "nothing new starts, what runs
  finishes". A run in flight succeeds and is not killed; the story and the
  pull request do not start; status line, board, Inbox pane, `inbox list`,
  `inbox batch` and `inbox tui` show since when and the note.
- `resume`: "resume". The story's run starts, the pull request is merged, and
  none of those views says paused.
- `a_deploy_keeps_the_pause`: "a deploy keeps the pause". The built
  `b42 deploy --main` ends as `done` with `current` on the new commit; the
  pause has the same time and note; the story starts only after `resume`.
- `from_the_board`: "from the board". `p`, the note and Enter are typed into
  the real `b42 board` in a pseudo terminal.

Real: the `b42` binary, the panes, the story scheduler, the step runner, the
merge queue and Postgres. Faked: GitHub, the agent's container, and for the
deploy cargo, herdr, the releases and (outside CI) docker.

No story test was read. `tests/common/mod.rs` and `tests/pattern.rs` of the
acceptance crate were read to learn the pattern.

## Assumptions

- ASSUMPTION: `b42d` itself is not run, as it needs Docker, GitHub and a
  login. One pass of its story scheduler and merge queue stands for the
  daemon. The step of a story is a test stepper that calls the real runner.
- ASSUMPTION: "goes live" means the deploy ends as `done`, `current` points at
  the new commit and that commit wrote a heartbeat. The fake release's
  `b42 up` writes only that heartbeat; no new daemon runs.
- ASSUMPTION: "since when" is the minute of the pause in the host's time zone
  (the tests set `TZ=UTC`), and "why" is the note.
- ASSUMPTION: "the Inbox" is both the pane of `b42 inbox` and the `b42 inbox`
  commands that show items.
- ASSUMPTION: the deploy test takes the real docker when
  `B42_TEST_DB_CONTAINER` is set, as `.github/workflows/ci.yml` does. That path
  was not run here (no Docker). Without the variable, local Postgres 17
  programs stand in for the containers.

## Owner answers

none

## Next

- CI is the first run of the deploy test with a real docker. It also needs
  `psql` and `script` on the runner.
- Run alone, the package needs `cargo build -p b42` first.
- `b42_agent::fake` is behind the `testing` feature, which `-p b42-acceptance`
  does not turn on, so the tests use `ClaudeAgent` with a fake container.
- In this step's image `CARGO_HOME` (`/home/claude/.cargo`) was not readable;
  the builds used `CARGO_HOME=/tmp/cargo-home`.
