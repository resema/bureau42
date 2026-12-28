# Fix #189: one config file for the settings and the `[agent]` table

## State

Fixed. `cargo nextest run --workspace --profile ci` ran 1081 tests: all
passed, 1 skipped, both bug189 tests included. Clippy with `-D warnings` and
`cargo fmt --check` pass. Not tried on a live daemon, and no real Codex run.

- The settings accept an `[agent]` table and do not look inside it.
- The `[agent]` table comes from `$B42_CONFIG`, else from
  `~/.config/bureau42/config.toml`. An empty `B42_CONFIG` counts as unset.
- An unknown key inside `[agent]` or a step is now an error that names the file
  and the key. An unknown key elsewhere is refused by the settings, as before.
- A missing default file means Claude. A missing `$B42_CONFIG` file is still an
  error for the agent table, as before.
- The path rule is written twice, in `b42-store/src/settings.rs` and in
  `b42-agents/src/lib.rs`. One shared function needs a new dependency, so a
  change to `Cargo.toml` and `Cargo.lock`, which are protected paths.
- Added one unit test in `b42-agents` for unknown keys. No existing test is
  changed. README and two design docs name the new default path.

## Assumptions

- ASSUMPTION: an unknown key inside `[agent]` must be an error too (expected
  behaviour 3 of the issue).
- ASSUMPTION: two copies of the short path rule are better than a new
  dependency of `b42-agents` on `b42-store`.
- ASSUMPTION: the `[agent]` table is still read when `b42d` starts, not at each
  pass ("read again at each use where it is today").

## Owner answers

none

## Next

- After the deploy, add `[agent.steps.test]` with `agent = "codex"` to the
  config file and restart the daemon (`b42 down`, `b42 up`).
- A typo inside `[agent]` now stops `b42d` at start and `b42 step run`.
- The Codex design doc asks for the Keychain item `bureau42-codex-api-key`
  before the first real Codex run.
