# Handoff: Test of story `registry`, feature #230

## State

- New tests, all failing now:
  - `crates/b42-agents/tests/registry.rs` (2): lookup of an adapter no step
    is routed to; the table and the unknown name error use the one list.
  - `crates/b42-runner/tests/defaults.rs` (7): empty `StepSpec`; a fake
    adapter's defaults in the run's row and command; only the unnamed part
    is filled; filled before the input hash; Claude's model and effort as
    today; `b42 step run` with no model; its help names no model.
- Stubs (`todo!()`) in `crates/b42-agents/src/lib.rs`, in a second
  `impl Registry`: `Registry::adapter(name)` and `Registry::names()`.
- Ran `b42-agents` and `b42-runner`: the 9 new tests fail, 121 pass, 1 is
  skipped. Ran `b42-wire`, `b42`, `b42d` and `b42-acceptance`: 526 passed.
  `cargo fmt --all --check` passed.
- The acceptance demo of the feature needs the fake CLI of later stories, so
  no test here covers one of its scenarios.

## Assumptions

- ASSUMPTION: the public lookup is the associated function
  `Registry::adapter(name) -> Option<Arc<dyn AgentCli>>`. The spec says
  `adapter(name)`, but a private free function has that name, and a stub may
  only add lines, so it could not be made public.
- ASSUMPTION: `Registry::names() -> Vec<&'static str>` gives the names of the
  list. The spec names no such function; the test needs the list to check
  that the table and the error follow it.
- ASSUMPTION: what `Registry::route` returns for a Claude step with nothing
  named (`None` or Claude's defaults) is free. No new test asserts it.
- ASSUMPTION: the help may still name a default effort. The test only
  forbids model and vendor names.
- ASSUMPTION: the `b42 step run` test sets `B42_DATABASE_URL` and
  `B42_RUNS_DIR` in its process. This is safe under nextest, which runs each
  test in its own process.

## Owner answers

none

## Next

- `Registry::adapter` and `Registry::names` should read the one list; the
  private `adapter` function can give way to them.
- `run_step` must fill the empty model and effort early: the budget judgment
  of a billed run reads `spec.model` before the input hash does. Codex's
  default model is empty and stays empty.
- `cli::run` must leave model and effort empty when no flag is given.
- The `b42 step run` test expects exit code 3 (same input). Today it goes on
  to the Keychain and fails there.
- `crates/b42-agents/src/lib.rs` has unit tests of its own, and one asserts
  `(None, None)` for a Claude route.
