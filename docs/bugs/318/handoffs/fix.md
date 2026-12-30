# Bug #318: fix

## State

- Panes now hold a pool of 1 (`b42_store::connect_pane_from_env`): board,
  inbox, steps, prs, plan, plan-selected, cost, db, feature rail and spec,
  step follow. b42d and the other commands keep the pool of 10.
- `b42` and `b42d` name their connections: the command without `--repo`
  (`b42 feature 179 --spec`), or `b42d`. The name replaces one in the URL.
- The DB pane shows «connections N of M used» and, at its end, the count per
  name. Both cover the whole server.
- `b42 stuck` reports `database: N of M connections in use` above 80 %. The
  observer uses the same look, so it also raises an Inbox item for it.
- Closing a workspace needed no change: the reproduce step found that the
  pane processes end on hang-up, and the closing test now passes.
- Both tests of `crates/b42/tests/bug318.rs` pass; no test file changed.
- New unit tests: the 80 % limit (`b42-store`) and the DB pane's lines
  (`b42-board`). No test runs `b42 stuck` with a server above 80 %.
- `cargo nextest run` with `--profile ci` for the changed crates and their
  dependants: 1476 passed, 4 skipped. Clippy and the format check are clean.
- Run on Linux only, not on macOS. herdr itself was not run.

## Assumptions

- ASSUMPTION: 1 connection is enough for a pane that reads every 2 s (issue).
  No pane code found takes a second connection while it holds one.
- ASSUMPTION: the 80 % limit of `b42 stuck` (issue).
- ASSUMPTION: a process's `application_name` is its command without `--repo`.
- ASSUMPTION: closing a herdr workspace hangs up the terminals of its panes.

## Owner answers

- «make sure closed features are also closing db connections» (2026-12-30,
  quoted in the issue).

## Next

- QUESTION: should `b42 stuck` report above 80 % of `max_connections`, as the
  issue assumes and this fix does?
- ADR-0023 and the requirements of `b42 stuck` and the DB pane do not name the
  connections yet. The code now does more than they say.
- `b42 stuck` counts the whole server. On a test server that many tests share,
  a count above 80 % would add a line to the looks that
  `crates/b42/tests/stuck.rs` compares.
- A `b42` process that a test starts with a `TestSchema` URL now carries its
  own name, so dropping the schema no longer ends its connections.
- Running panes keep the old pool until they are restarted on the new build.
