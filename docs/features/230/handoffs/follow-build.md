# Handoff: Build of story `follow`, feature #230

## State

- `b42 step follow <run>` takes the adapter of the agent in the run's row,
  whatever the settings route the step to now.
- A run whose adapter has no interactive mode gets
  `<A> has no live chat yet: this view is read only.` as its first line, also
  while it still runs. It goes by `capabilities().interactive`.
- A run of an unknown agent shows its transcript lines unchanged and no such
  line. It no longer fails.
- Changed: `crates/b42-runner/src/follow.rs` and `crates/b42/src/main.rs`.
  `follow::run` now takes a lookup that returns `Option`. `follow` and
  `render` keep their signatures.
- `Cargo.toml` and `Cargo.lock` are unchanged: `crates/b42` already depended
  on no adapter crate and its `src` names none.
- `cargo nextest run` with `--profile ci` for `b42`, `b42-runner`,
  `b42-agents`, `b42-wire`, `b42d` and `b42-acceptance`: 757 passed, 1
  skipped. The five tests of `follow_agent.rs` are among them.
- `cargo clippy -p b42 -p b42-runner --all-targets -- -D warnings` passed.

## Assumptions

- ASSUMPTION: "as they are" includes indent, blank lines and control
  characters. Only the newline is taken off and written again.
- ASSUMPTION: a last line without a newline of a known agent is now trimmed
  at its end only, like every other line.
- ASSUMPTION: `CARGO_HOME=/tmp/cargo-home` is a fair way to run the tests
  here, as the set cargo home is not writable.

## Owner answers

none

## Next

- `b42_agents::recorded_agent` still gives "no agent reads as Claude"; `main.rs`
  turns its error for an unknown name into "no adapter".
- For an unknown agent, terminal escape sequences in the transcript reach the
  terminal as they are, as the spec asks. The agent writes that text, so a
  reviewer may want them filtered later.
- As before, bytes that are not UTF-8 are replaced, and so may be a character
  that is split between two reads of a running transcript.
