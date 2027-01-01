# Resolve handoff, bug #393

## State

`origin/main` is merged into `bug/393`. There were two conflicts:

- `crates/b42-bug/src/question.rs`: the fix of #393 and the fix of #384 both
  changed how a yes counts. `Row::approved` now does both: the note starts
  with `yes`, and the yes is not an unconfirmed one of bureau42. Test change
  questions and the new Resolve send-back both use it.
- `playbooks/resolve.md`: item 6 keeps the default branch's sentence on
  bureau42's notes, followed by the fix's sentences on `back to Build` and
  `TEST CHANGE:`.

`cargo nextest run --workspace --profile ci` on the merged tree: 2157 passed,
4 skipped. `cargo fmt --check` is clean. Clippy on `b42-bug` and `b42-feature`
reports only an unused dependency `b42-auto` in the `b42-bug` manifest.

The shared Cargo cache is read-only in this run, so the tests ran with
`CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: the rule of bug #384 also holds for the send-back of bug #393: a
  yes of bureau42 sends no story back until the owner keeps its decision.

## Owner answers

none

## Next

- No test covers a bureau42 yes on a Resolve `back to Build` question. The
  #384 tests cover test change questions of Build and of the bug lane.
- While such a yes is not kept, the pull request is queued again as for any
  other Resolve question. If the owner keeps it later, the send-back is acted
  on only once the story is `queued` with no queue entry.
