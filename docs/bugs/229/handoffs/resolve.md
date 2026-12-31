# Handoff: resolve #229

## State

- Merged `origin/main` (12552f6) into `bug/229` with a merge commit.
- Conflict in `crates/b42-runner/src/runner.rs`: both sides added `agent` to
  the same insert. Kept one statement, in `main`'s layout.
- Conflict in `crates/b42-agents/src/lib.rs`: each side added a test at the
  same place. Kept both tests.
- Without a textual conflict, `main`'s `0051_run_cli.sql` (#190) also adds
  `step_runs.agent`. I deleted this branch's `0050_run_agent.sql`, which
  would have added the column twice. It also shared its number with `main`'s
  `0050_questions.sql`.
- The column is now `main`'s: `text not null default 'claude'`.
- Updated two comments in `follow.rs` and `b42-agents` that said the column
  could be empty.
- `cargo nextest run --workspace --profile ci`: 1467 passed, 4 skipped.
  Clippy with `-D warnings` and `cargo fmt --check` are clean. No test was
  changed beyond keeping both sides' tests.

## Assumptions

- ASSUMPTION: `main`'s rule for old rows (they are Claude's) replaces this
  fix's earlier assumption that their agent stays null.
- ASSUMPTION: no database that must be kept has applied this branch's
  `0050_run_agent.sql`, since it was never on `main`. One that had would need
  to be recreated.

## Owner answers

none

## Next

- `fix.md` is out of date on two points: the migration `0050_run_agent.sql`
  is gone, and rows from before are labelled `claude`, not null. This also
  covers any Codex run recorded before the column: it reads as Claude's.
- `recorded_agent` still accepts no record and reads it as Claude. The column
  cannot be null, so only its unit test reaches that case.
