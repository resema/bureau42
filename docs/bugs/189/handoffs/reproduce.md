# Reproduce #189: the `[agent]` table and the plan-window guard

## State

Two tests show the bug. Both fail on the current code. No product code is
changed.

- `crates/b42-store/tests/agent_table.rs`: a settings file with
  `usage_limit_percent = 85` and `[agent.steps.test]` makes `usage::guard`
  fail with "unknown field" for `agent`, at line 3 of the file.
- `crates/b42-agents/tests/config_file.rs`: with `B42_CONFIG` unset and that
  file at `~/.config/bureau42/config.toml`, `Registry::from_env` routes the
  Test step to `claude`, not `codex`.

Run them with:

    b42-postgres
    cargo nextest run -p b42-store -p b42-agents --profile ci \
      -E "test(bug189)"

`cargo fmt --check` and clippy on these two crates pass. I ran only the two new
tests, not the whole workspace suite.

No test was added for "a key that neither knows is still an error". For the
settings, the unit test in `crates/b42-store/src/settings.rs` already refuses
an unknown key (`usage_limit = 95`).

## Assumptions

- ASSUMPTION: after the fix, `Registry::from_env()` still finds the default
  file from `HOME` alone, with no earlier call such as
  `b42_store::settings::enable()`. If the fix needs such a call, the
  `b42-agents` test has to make it too.
- ASSUMPTION: the guard and the routing may be shown by two separate tests,
  one per crate, so that no `Cargo.toml` changes.
- ASSUMPTION: "the other steps to Claude" is shown well enough by
  `reproduce`, `fix`, `build` and `accept`.

## Owner answers

none

## Next

- The fix has to do both: let the settings accept `[agent]`, and read the
  table from the default path when `B42_CONFIG` is unset.
- Keep `deny_unknown_fields` behaviour for other keys: the error must name the
  file and the key. The `[agent]` reader ignores unknown keys today, both at
  the top level and, as read in the code, inside `[agent]`. Whether a typo
  inside `[agent]` must be an error is for the fix step to cover.
- `b42d` builds its `Registry` at `crates/b42d/src/main.rs:210` and `b42` at
  `crates/b42/src/main.rs:560`; both need the same file as the settings.
- `b42-agents` has a unit test
  (`only_a_named_file_is_read_and_a_named_missing_one_is_an_error`) and module
  docs that say only `$B42_CONFIG` names the file. The issue changes that
  rule.
- The issue keeps "no file: Claude". A missing default file must therefore not
  be an error, while today a missing `$B42_CONFIG` file is one for the agent
  table and not for the settings.
