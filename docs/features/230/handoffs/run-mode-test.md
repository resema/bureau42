# Handoff: Test of story `run-mode`, feature #230

## State

- New file `crates/b42-runner/tests/fallbacks.rs`: 9 tests with a fake
  adapter of its own. They cover the headless fallback, the stored mode, a
  reported session id, an interactive run without a chosen id (stored, read,
  typed text), a chosen id, no permission item without prompts, the
  `run_args` limits and the migration of old rows.
- `crates/b42-herdr/tests/feature_ws.rs`: 2 new tests (story run and bug run:
  the pane attaches or follows by the stored mode). The listed test
  `sys42_the_store_decides_...` now reads `step_runs.interactive`.
- Stub: `crates/b42-runner/src/runtime.rs` has the new trait method
  `ContainerRuntime::start_in(&self, spec, mode: RunMode)`, body `todo!()`.
  Nothing calls it yet.
- Ran `b42-runner`, `b42-herdr` and every crate that depends on one: 1899
  tests, 1887 passed, 12 failed, 3 skipped. The 12 are the new and changed
  tests, each on the missing column `step_runs.interactive`.
- With a temporary migration (removed again), 9 of these 12 still failed, on
  assertions: the mode and the panes follow the session id, and a reported id
  is not recorded. The other 3 need only the column.
- `cargo clippy -p b42-runner -p b42-herdr --all-targets -- -D warnings`
  passed.

## Assumptions

- ASSUMPTION: the new runtime method is named `start_in`. The spec asks for a
  method and names none.
- ASSUMPTION: the runner tells an interactive run's runtime the mode through
  `start_in`. A headless run may use `start` or `start_in(Headless)`.
- ASSUMPTION: the new migration has a number above 0061. The test of old rows
  applies 1 to 61, inserts rows and then applies the rest.
- ASSUMPTION: the feature's demo scenarios are acceptance tests in
  `crates/b42-acceptance`, outside this story's paths, so none is written
  there. Of "a CLI with fewer capabilities still runs", the headless run and
  the following pane are tested here; "no plan window holds it" is not.
- ASSUMPTION: `CARGO_HOME=/tmp/cargo-home` is a fair way to run the tests
  here, as the set cargo home is not writable.

## Owner answers

none

## Next

- `step_runs.agent` exists (migration 0051). Do not add it again.
- `start_in` needs a real default body, `self.start(spec).await`: other test
  runtimes do not implement it. `DockerCli` has to override it.
- `ContainerSpec::interactive()` reads the session id, and `run_args` and
  `DockerCli::start` use it. An interactive run without an id needs the mode
  instead. `run_args(spec)` keeps its signature, and the tests in
  `interactive.rs` still expect TTY arguments for a spec with an id.
- Places that read the presence of a session id: `runner.rs` (launch mode and
  the session tail), `panes::interactive_runs`, `feature_ws::load_wanted`.
- `SessionTail::new` takes a `SessionRef`; a run without an id needs `None`.
- The docs of the spec (new ADR, arc42 6, system.md, feature.md) come first
  and have no tests.
