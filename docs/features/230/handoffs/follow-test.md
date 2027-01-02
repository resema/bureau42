# Handoff: Test of story `follow`, feature #230

## State

- New file `crates/b42/tests/follow_agent.rs`, five tests of the built
  `b42 step follow` under Claude-only settings. No stubs, no other change.
- All five fail today, each for the missing behaviour:
  - `a_codex_run_under_claude_settings_is_read_only_and_rendered_by_codex`:
    no first line.
  - `the_live_chat_line_goes_by_the_capability_not_by_the_wish`: no line for
    Codex. It also checks that Claude runs get none.
  - `a_followed_codex_run_says_read_only_first_while_it_still_runs`: no line.
  - `a_kimi_run_without_a_live_chat_is_named_in_the_first_line`: no line.
  - `a_run_of_an_unknown_agent_shows_its_raw_lines_and_no_live_chat_line`:
    exit 1, `no adapter for the run's agent`.
- `cargo nextest run -p b42 --profile ci`: 319 run, 314 passed, and the five
  above failed. Clippy on the new test and `cargo fmt --check` passed.
- Two points of the spec have no new test, as they hold today:
  - "No agent reads as Claude": `step_runs.agent` is not null, so no row can
    lack it. The unit test `a_recorded_agent_gets_its_own_adapter` in
    `crates/b42-agents/src/lib.rs` covers `None`.
  - "`crates/b42` no longer depends on or names an adapter crate": its
    manifest and `src` name none. Story `name-check` adds the CI check.

## Assumptions

- ASSUMPTION: the first line is printed as soon as the pane follows a run,
  not only once the run has ended.
- ASSUMPTION: for an unknown agent the output is the transcript's lines,
  unchanged (indent kept, no added blank line), then the usual
  `== run <id> <status>` line.
- ASSUMPTION: `CARGO_HOME=/tmp/cargo-home` is a fair way to run the tests
  here, as the set cargo home is not writable.

## Owner answers

none

## Next

- `b42_agents::recorded_agent` errors on an unknown name, and a unit test
  asserts that. `crates/b42-agents` is outside the story paths, so handle the
  unknown name in `main.rs` or `follow.rs`. `Registry::adapter(name)` returns
  `None` for it.
- `crates/b42-runner/tests/follow.rs` calls `follow` and `render` with an
  adapter and is outside the story paths: keep both signatures.
  `follow::run` may change.
- `follow` now trims each line (`trim_end`, and `trim` on the last one). Raw
  lines must keep their indent, and an empty rest must print nothing.
- The first line goes by `capabilities().interactive` of the run's adapter,
  not by `step_runs.interactive` or `$B42_RUN_MODE`.
