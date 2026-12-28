# Handoff: Cut #230

## State

- Wrote `docs/features/230/stories.toml`: 11 stories that build SYS-160 to
  SYS-169.
- Order: `seam` first. Then `agent-user`, `registry` and `run-mode` side by
  side. `follow`, `limits`, `cost-pane`, `name-check` and `guide` come next.
  `fake-cli` and `fake-end-to-end` are last.
- Stories that share a file are ordered by `after`.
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
2026-12-28).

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
