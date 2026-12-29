# Handoff: Cut #230

## State

- `docs/features/230/stories.toml` holds 11 stories that build SYS-160 to
  SYS-169. Numbers and ids are those of the first run.
- Order: `seam` first. Then `agent-user` and `registry` side by side.
  `run-mode` follows `registry`. `follow`, `limits`, `cost-pane`,
  `name-check` and `guide` come next. `fake-cli` and `fake-end-to-end` are
  last.
- Stories that share a file are ordered by `after`.
- Fixed from the Check step:
  - `run-mode` passes the stored mode to the runtime beside the spec, so
    `ContainerSpec` gains no field and the two existing tests still compile.
    The proposed fix (change those tests) was not taken: a Test step cannot
    add a struct field by a stub, so its tests would not compile.
  - `registry` removes the runner's Claude model and effort and now runs
    before `run-mode`.
  - `cost-pane` names the window's agent in the window texts and changes one
    test in `crates/b42-board/tests/cost.rs`.
- Also fixed, same cause as the first: `seam` now says how its changed Codex
  tests compile before the new names exist.
- Only the plan and this handoff changed. Nothing was run or tested.
- The clone has none of #229, F190 or #184 (the code is the fact).

## Assumptions

- ASSUMPTION: #229 and F190 are merged before the stories are built. If #229
  did not add `step_runs.agent`, `run-mode` adds it. If F190 is missing,
  `limits` is much larger than it reads and should be cut again.
- ASSUMPTION: if #184 is built before `seam`, wiring the adapter's hosts and
  login forms needs only `crates/b42-runner/src/egress.rs` besides the seam's
  other paths. If its scan or list sits elsewhere, the paths need widening.
  If #184 is not built, `seam` only declares both methods.
- ASSUMPTION: no run pane title names Claude in the code, so no story changes
  pane titles for SYS-162.
- ASSUMPTION: `Cargo.lock` and the adapter's dependency line count as part of
  "one registry arm".
- ASSUMPTION: the agent's name in the window texts is its id with the first
  letter in upper case. The pane then says "Claude's rate limits", no longer
  "Claude Code's".
- ASSUMPTION: unit tests inside `src` files are not protected tests
  (`bureau42.toml` names `crates/*/tests/**`), so Build may change them.
- ASSUMPTION: `limits` can keep the signatures existing tests call, so it names
  no changed test.
- ASSUMPTION: the golden tests of Claude can map the old home to the new one
  in code, so that no fixture file is edited.
- ASSUMPTION: the Accept step writes `f230.rs`; `fake-end-to-end` only adds
  the dependencies it needs.
- ASSUMPTION: `b42-acceptance` enabling the feature `fake` turns it on for the
  whole workspace test build, so the `b42` under test knows `fake`.
- ASSUMPTION: the end-to-end run needs no Docker. That the script runs in
  `images/agent-fake` is shown by hand.

## Owner answers

The issue's words, owner, 2026-12-28: "I also want to be able to extend with a
third or forth cli like codex, claude. There shall be an easy way to expand
b42." And: "I also do not want a vendor lock in!" Proof with a fake CLI (owner,
2026-12-28). The note on this rerun holds the Check step's three findings.

## Next

- Check that #229 and F190 are on the default branch before the first story.
- Protected paths will ask the owner: `images/**`, `**/Cargo.toml`,
  `Cargo.lock`, migrations, `runtime.rs`, `b42-wire/src/agent.rs`, and
  Claude's `launch.rs` and `permission.rs`.
- The owner rebuilds both agent images when `agent-user` is deployed. The
  daemon and the images must change the home together, so do not deploy
  between them.
- The guide is not in the paths of `fake-cli`. A gap found there is a fix to
  `guide`, so that the fake's commit stays within the guide's places.
- #184 will add a field to `ContainerSpec` (arc42 5). The two tests that build
  it field by field will then need an edit that a Test step cannot compile.
